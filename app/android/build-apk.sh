#!/usr/bin/env bash
# GlassHome P0: hand-rolled APK build (no Gradle, no Java).
#
# Architecture (docs/decisions.md): the framework's android.app.NativeActivity
# loads libmain.so and dlsym's ANativeActivity_onCreate — provided by the
# android-activity crate — which calls Rust's android_main. So the APK is:
#   AndroidManifest (aapt2 link) + lib/<abi>/libmain.so  ->  zipalign -> sign
# Usage: ./build-apk.sh [x86_64|aarch64]
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
SDK="/c/Users/bunra/AppData/Local/Android/Sdk"
BT="$SDK/build-tools/36.0.0"
PLATFORMS="$SDK/platforms/android-36/android.jar"
[ -f "$PLATFORMS" ] || PLATFORMS="$SDK/platforms/android-37.0/android.jar"
[ -f "$PLATFORMS" ] || { echo "android.jar not found (install a platform)"; exit 1; }

export PATH="/c/Users/bunra/mingw64/mingw/mingw64/bin:$PATH"
NDK="$SDK/ndk/27.2.12479018"
export ANDROID_NDK_HOME="$NDK"

ABI="${1:-x86_64}"
if [ "$ABI" = "x86_64" ]; then
  TARGET="x86_64-linux-android"
else
  TARGET="aarch64-linux-android"
  rustup +stable-x86_64-pc-windows-gnu target add aarch64-linux-android >/dev/null 2>&1 || true
fi
SO="$ROOT/app/rust/target/$TARGET/release/libmain.so"

BUILD="$HERE/build/$ABI"
rm -rf "$BUILD"
mkdir -p "$BUILD"

echo "==> [1/4] Rust cdylib (libmain) for $TARGET"
cd "$ROOT/app/rust"
export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$NDK/toolchains/llvm/prebuilt/windows-x86_64/bin/x86_64-linux-android28-clang.cmd"
export CARGO_TARGET_X86_64_LINUX_ANDROID_AR="$NDK/toolchains/llvm/prebuilt/windows-x86_64/bin/llvm-ar.exe"
if [ "$ABI" = "aarch64" ]; then
  export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$NDK/toolchains/llvm/prebuilt/windows-x86_64/bin/aarch64-linux-android28-clang.cmd"
  export CARGO_TARGET_AARCH64_LINUX_ANDROID_AR="$NDK/toolchains/llvm/prebuilt/windows-x86_64/bin/llvm-ar.exe"
fi
cargo +stable-x86_64-pc-windows-gnu build --release --target "$TARGET" 2>&1 | grep -E "Finished|error" | head -5
[ -f "$SO" ] || { echo "missing $SO"; exit 1; }

echo "==> [2/4] aapt2: link manifest (no resources for the P0 spike)"
"$BT/aapt2" link \
  --manifest "$HERE/AndroidManifest.xml" \
  -I "$PLATFORMS" \
  --min-sdk-version 28 \
  --target-sdk-version 36 \
  -o "$BUILD/base.apk"

echo "==> [3/4] placeholder classes.dex + lib/$ABI/libmain.so + zipalign"
# Android rejects an APK with no classes.dex, but P0 compiles no Java
# (NativeActivity is a framework class). Ship a one-class placeholder.
# d8 (R8) takes --output <dir> and writes classes.dex inside it; run it
# via java -cp d8.jar because the .bat mangles args on this box.
mkdir -p "$BUILD/dexgen"
printf 'package com.glasshome; final class Placeholder {}\n' > "$BUILD/dexgen/Placeholder.java"
javac --release 11 -classpath "$PLATFORMS" -d "$BUILD/dexgen" "$BUILD/dexgen/Placeholder.java"
java -cp "$BT/lib/d8.jar" com.android.tools.r8.D8 --release --min-api 28 \
  --lib "$PLATFORMS" --output "$BUILD/dexgen" "$BUILD/dexgen/com/glasshome/Placeholder.class"
# No `zip` on this box; use Python's zipfile (then zipalign fixes alignment).
python - "$BUILD/base.apk" "$BUILD" "$ABI" "$SO" <<'PY'
import sys, zipfile
base, b, abi, so = sys.argv[1:5]
with zipfile.ZipFile(base, 'a') as z:
    z.write(b + "/dexgen/classes.dex", "classes.dex")
    z.write(so, f"lib/{abi}/libmain.so")
print("added classes.dex + lib/%s/libmain.so" % abi)
PY
"$BT/zipalign" -f 4 "$BUILD/base.apk" "$BUILD/aligned.apk"

echo "==> [4/4] apksigner (debug keystore)"
KS=/c/Users/bunra/.android/debug.keystore
if [ ! -f "$KS" ]; then
  mkdir -p "$(dirname "$KS")"
  keytool -genkeypair -keystore "$KS" -alias androiddebugkey \
    -storepass android -keypass android -dname "CN=Android Debug,O=Android,C=US" \
    -keyalg RSA -keysize 2048 -validity 10000 2>/dev/null
fi
# apksigner ships as a .bat on this SDK; PowerShell invokes it reliably
# (cmd //c mangles the .bat path quoting on Git-Bash). Convert to Windows
# paths and expand the bash vars into the -Command string.
WIN_BT="$(cygpath -w "$BT")"
WIN_KS="$(cygpath -w "$KS")"
WIN_BUILD="$(cygpath -w "$BUILD")"
powershell -NoProfile -Command "& '$WIN_BT/apksigner.bat' sign --ks '$WIN_KS' --ks-pass pass:android --ks-key-alias androiddebugkey --key-pass pass:android --out '$WIN_BUILD/GlassHome-$ABI.apk' '$WIN_BUILD/aligned.apk'"

echo
echo "APK: $BUILD/GlassHome-$ABI.apk ($(du -h "$BUILD/GlassHome-$ABI.apk" | cut -f1))"
echo "Install: $SDK/platform-tools/adb.exe install -r $BUILD/GlassHome-$ABI.apk"
echo "Run:     $SDK/platform-tools/adb.exe shell am start com.glasshome/android.app.NativeActivity"
