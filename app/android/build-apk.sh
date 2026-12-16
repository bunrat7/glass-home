#!/usr/bin/env bash
# GlassHome APK build (no Gradle, no Java/Kotlin sources).
#
# Architecture (docs/decisions.md): the framework's android.app.NativeActivity
# loads libmain.so and dlsym's ANativeActivity_onCreate — provided by the
# android-activity crate — which calls Rust's android_main. So the APK is:
#   AndroidManifest + res/ (aapt2 link) + classes.dex + lib/<abi>/libmain.so
#   -> zipalign -> apksigner
#
# Usage: ./build-apk.sh [x86_64|aarch64|universal]
#   universal  both ABIs in one APK (the GitHub release artifact)
#
# Signing:
#   Debug (default): ~/.android/debug.keystore (password "android").
#   Release: set GLASSHOME_KEYSTORE + GLASSHOME_KEYSTORE_PASS and optionally
#            GLASSHOME_KEY_ALIAS / GLASSHOME_KEY_PASS. scripts/release.sh sets
#            these for the project key.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"

# ----- Android SDK / NDK discovery (Windows Git-Bash first, then POSIX) -----
if [ -z "${ANDROID_HOME:-}" ]; then
  for candidate in \
    "/c/Users/bunra/AppData/Local/Android/Sdk" \
    "$HOME/Android/Sdk" \
    "$HOME/Library/Android/sdk" \
    "/usr/local/lib/android/sdk"; do
    if [ -d "$candidate" ]; then ANDROID_HOME="$candidate"; break; fi
  done
fi
[ -n "${ANDROID_HOME:-}" ] || { echo "ANDROID_HOME is not set and no SDK was found"; exit 1; }
SDK="$ANDROID_HOME"
BT="$(ls -d "$SDK"/build-tools/*/ 2>/dev/null | sort -V | tail -1)"; BT="${BT%/}"
NDK="${ANDROID_NDK_HOME:-$(ls -d "$SDK"/ndk/*/ 2>/dev/null | sort -V | tail -1)}"; NDK="${NDK%/}"
JAR="$(ls -d "$SDK"/platforms/android-*/ 2>/dev/null | sort -V | tail -1)"; JAR="${JAR%/}/android.jar"
[ -x "$BT/aapt2" ] || [ -x "$BT/aapt2.exe" ] || { echo "aapt2 not found under $BT"; exit 1; }
[ -f "$JAR" ] || { echo "android.jar not found (install a platform)"; exit 1; }
[ -d "$NDK" ] || { echo "NDK not found (set ANDROID_NDK_HOME)"; exit 1; }

HOST_TAG="linux-x86_64"
case "$(uname -s)" in
  MINGW*|MSYS*|CYGWIN*) HOST_TAG="windows-x86_64"; export PATH="/c/Users/bunra/mingw64/mingw/mingw64/bin:$PATH" ;;
  Darwin*) HOST_TAG="darwin-x86_64" ;;
esac
export ANDROID_NDK_HOME="$NDK"

# Host cargo toolchain: this box has no MSVC linker, so the GNU toolchain is
# the working host (TOOLCHAIN.md). Linux CI just uses the default stable.
CARGO=(cargo)
RUSTUP_TOOLCHAIN=""
case "$(uname -s)" in
  MINGW*|MSYS*|CYGWIN*) CARGO=(cargo +stable-x86_64-pc-windows-gnu); RUSTUP_TOOLCHAIN="+stable-x86_64-pc-windows-gnu" ;;
esac

ABI="${1:-x86_64}"
case "$ABI" in
  x86_64)    ABIS=(x86_64);    TARGETS=(x86_64-linux-android) ;;
  aarch64)   ABIS=(aarch64);   TARGETS=(aarch64-linux-android) ;;
  universal) ABIS=(x86_64 aarch64); TARGETS=(x86_64-linux-android aarch64-linux-android) ;;
  *) echo "usage: $0 [x86_64|aarch64|universal]"; exit 2 ;;
esac

BUILD="$HERE/build/$ABI"
rm -rf "$BUILD"
mkdir -p "$BUILD"

echo "==> [1/4] Rust cdylib (libmain) for ${TARGETS[*]}"
cd "$ROOT/app/rust"
for t in "${TARGETS[@]}"; do
  if [ "$t" = "aarch64-linux-android" ]; then
    rustup ${RUSTUP_TOOLCHAIN} target add aarch64-linux-android >/dev/null 2>&1 || true
  fi
  base="$NDK/toolchains/llvm/prebuilt/$HOST_TAG/bin/${t}28-clang"
  if [ "$HOST_TAG" = "windows-x86_64" ]; then
    tool="$base.cmd"; cxx="${base}++.cmd"
  else
    tool="$base"; cxx="${base}++"
  fi
  [ -f "$tool" ] || { echo "clang not found for $t under $NDK"; exit 1; }
  ar="$NDK/toolchains/llvm/prebuilt/$HOST_TAG/bin/llvm-ar"
  [ -f "$ar" ] || ar="$ar.exe"
  upper="$(echo "$t" | tr 'a-z-' 'A-Z_')"
  export "CARGO_TARGET_${upper}_LINKER=$tool"
  export "CARGO_TARGET_${upper}_AR=$ar"
  export "CC_${upper}=$tool"
  export "CXX_${upper}=$cxx"
  export "AR_${upper}=$ar"
done
"${CARGO[@]}" build --release --target "${TARGETS[0]}" 2>&1 | grep -E "Finished|error" | head -5
if [ "${#TARGETS[@]}" -gt 1 ]; then
  "${CARGO[@]}" build --release --target "${TARGETS[1]}" 2>&1 | grep -E "Finished|error" | head -5
fi
for t in "${TARGETS[@]}"; do
  [ -f "$ROOT/app/rust/target/$t/release/libmain.so" ] || { echo "missing libmain.so for $t"; exit 1; }
done

echo "==> [2/4] aapt2: compile resources + link manifest"
RES_ARGS=()
if [ -d "$HERE/res" ]; then
  "$BT/aapt2" compile --dir "$HERE/res" -o "$BUILD/res.zip"
  RES_ARGS=(-R "$BUILD/res.zip")
fi
"$BT/aapt2" link \
  --manifest "$HERE/AndroidManifest.xml" \
  -I "$JAR" \
  "${RES_ARGS[@]}" \
  --min-sdk-version 28 \
  --target-sdk-version 36 \
  -o "$BUILD/base.apk"

echo "==> [3/4] classes.dex + lib/<abi>/libmain.so + zipalign"
# Android rejects an APK with no classes.dex, but this APK compiles no Java
# (NativeActivity is a framework class). Ship a one-class placeholder.
mkdir -p "$BUILD/dexgen"
printf 'package com.glasshome; final class Placeholder {}\n' > "$BUILD/dexgen/Placeholder.java"
javac --release 11 -classpath "$JAR" -d "$BUILD/dexgen" "$BUILD/dexgen/Placeholder.java"
java -cp "$BT/lib/d8.jar" com.android.tools.r8.D8 --release --min-api 28 \
  --lib "$JAR" --output "$BUILD/dexgen" "$BUILD/dexgen/com/glasshome/Placeholder.class"
python - "$BUILD/base.apk" "$BUILD" "$ROOT/app/rust/target" "${ABIS[@]}" <<'PY'
import sys, zipfile
base, b, target_root, *abis = sys.argv[1:]
with zipfile.ZipFile(base, 'a') as z:
    z.write(b + "/dexgen/classes.dex", "classes.dex")
    for abi in abis:
        target = {"x86_64": "x86_64-linux-android", "aarch64": "aarch64-linux-android"}[abi]
        so = f"{target_root}/{target}/release/libmain.so"
        z.write(so, f"lib/{abi}/libmain.so")
        print(f"added lib/{abi}/libmain.so")
print("added classes.dex")
PY
"$BT/zipalign" -f 4 "$BUILD/base.apk" "$BUILD/aligned.apk"

echo "==> [4/4] apksigner"
if [ -n "${GLASSHOME_KEYSTORE:-}" ]; then
  KS="$GLASSHOME_KEYSTORE"
  STORE_PASS="${GLASSHOME_KEYSTORE_PASS:?set GLASSHOME_KEYSTORE_PASS}"
  KEY_ALIAS="${GLASSHOME_KEY_ALIAS:-glasshome}"
  KEY_PASS="${GLASSHOME_KEY_PASS:-$STORE_PASS}"
  echo "    release key: $KS (alias $KEY_ALIAS)"
else
  KS="$HOME/.android/debug.keystore"
  STORE_PASS=android
  KEY_ALIAS=androiddebugkey
  KEY_PASS=android
  if [ ! -f "$KS" ]; then
    mkdir -p "$(dirname "$KS")"
    keytool -genkeypair -keystore "$KS" -alias "$KEY_ALIAS" \
      -storepass "$STORE_PASS" -keypass "$KEY_PASS" -dname "CN=Android Debug,O=Android,C=US" \
      -keyalg RSA -keysize 2048 -validity 10000 2>/dev/null
  fi
  echo "    debug key (pass GLASSHOME_KEYSTORE for a release build)"
fi

OUT="$BUILD/GlassHome-$ABI.apk"
case "$(uname -s)" in
  MINGW*|MSYS*|CYGWIN*)
    # apksigner ships as a .bat on Windows; PowerShell invokes it reliably.
    WIN_BT="$(cygpath -w "$BT")"
    WIN_KS="$(cygpath -w "$KS")"
    WIN_BUILD="$(cygpath -w "$BUILD")"
    powershell -NoProfile -Command "& '$WIN_BT/apksigner.bat' sign --ks '$WIN_KS' --ks-pass 'pass:$STORE_PASS' --ks-key-alias '$KEY_ALIAS' --key-pass 'pass:$KEY_PASS' --out '$WIN_BUILD/GlassHome-$ABI.apk' '$WIN_BUILD/aligned.apk'"
    ;;
  *)
    "$BT/apksigner" sign --ks "$KS" --ks-pass "pass:$STORE_PASS" --ks-key-alias "$KEY_ALIAS" \
      --key-pass "pass:$KEY_PASS" --out "$OUT" "$BUILD/aligned.apk"
    ;;
esac

echo
echo "APK: $OUT ($(du -h "$OUT" | cut -f1))"
echo "Install: ${ANDROID_HOME}/platform-tools/adb install -r \"$OUT\""
