# GlassHome — toolchain pin

Per plan §4 / §8: pin and record exact versions from day one.

| Component | Version | Notes |
|---|---|---|
| Rust host (working) | stable-x86_64-pc-windows-gnu 1.99.1 | links host build scripts via MinGW |
| Rust host (MSVC) | stable-x86_64-pc-windows-msvc 1.99.1 | **cannot link here** (no MSVC `cl.exe`/`link.exe`; VS Build Tools install kept failing) |
| MinGW-w64 (host linker) | niXman 16.2.0-rt_v14-rev1 (UCRT) at `C:\Users\bunra\mingw64\mingw\mingw64` | provides `gcc`/`dlltool`/`ld` so the GNU toolchain can link host build scripts |
| Rust Android target | `x86_64-linux-android` (installed) | matches the x86_64 emulator; add `aarch64-linux-android` for real phones |
| NDK | 27.2.12479018 | target cdylib links with its `x86_64-linux-android28-clang.cmd` + `llvm-ar` |
| Build (P0) | **hand-rolled, no Gradle / no cargo-mobile2** | `app/android/build-apk.sh`: aapt2 + a placeholder `classes.dex` (javac+d8) + NDK `.so` + zipalign + apksigner |
| AGP / Gradle / Kotlin | deferred to P2 | the plan's `cargo-mobile` Android *shell* (Activity + PackageManager) lands at P2 with a Gradle project; P0 needs none |
| minSdk / targetSdk | 28 / 36 | plan §1; API 36 = installed platform |
| wgpu | 30.0.2 (pinned by rust-glass lock) | features: vulkan, gles, metal, dx12 (vulkan primary — D1) |
| rust-glass | v0.4.0 (git, forked at 92ca11a5) | fork diff: see below |
| android-activity | 0.6.1 (native-activity feature) | provides `ANativeActivity_onCreate` → Rust `android_main` (the P0 Android host) |

## Why MinGW + NDK (not MSVC, not cargo-mobile2)

- The MSVC Rust toolchain is the default, but this box has **no MSVC
  Build Tools** and the VS-2022-BuildTools winget install repeatedly
  failed (file-lock / silent-fail). Every host-side build (build scripts,
  final link of desktop binaries) needs *some* linker.
- The **GNU toolchain + MinGW** covers it: MinGW provides the `dlltool`/
  `ld` the MSVC-only `windows-*` crates need for host build scripts.
- For the **Android** target, the cdylib links with the **NDK's clang**;
  the host build scripts still go through MinGW. This path is fully
  self-contained (no MSVC, no cargo-mobile2, no Gradle) and is what the
  P0 spike used.
- `cargo-mobile2` (the maintained cargo-mobile successor, v0.23.0) is
  installable from git but also needs a host C++/linker; the hand-rolled
  APK route sidesteps it for P0/P1. Revisit at P2 when the full
  Gradle shell + `JNIShell` (app list, launch intents, files) is added.

## Fork diff (rust-glass, target < 500 lines)

The P0 device spike required these patches (each justified in
`docs/D1-gpu-backend.md` "Fixes applied"):

```
crates/rust-glass/src/app.rs     | run_ui -> pub; arboard clipboard gated off Android (facade)
crates/rust-glass/src/context.rs | apply_stats/paint/uploads/removed_images/ImageUpload -> pub;
                                    Context::with_font_data (F7 font seam); new() delegates
crates/rust-glass/src/lib.rs     | gpu module -> pub
crates/rust-glass/src/paint.rs   | DrawData/Paint/Cmd/LayerList/Shape* -> pub
crates/rust-glass/src/text.rs    | TextEngine::with_font_data (F7); new() delegates; face_count()
crates/rust-glass/src/gpu/mod.rs | Gpu::new clamps max_uniform_buffer_binding_size to the adapter
                                    (Vulkan min 16384 vs wgpu default 65536)
crates/rust-glass/Cargo.toml     | arboard moved to cfg(not(target_os = "android"))
```
≈ 160 changed lines — under the 500-line policy, each line traced to a
host requirement (F2/F4/Appendix A visibility, F7 fonts, F8 small-patch
policy, D1 GPU compatibility).

## Build commands (working, 2026-12-16)

```bash
# 1) Desktop proof of the glass pipeline (P0 go/no-go core; uses MinGW):
cd app/proof && cargo +stable-x86_64-pc-windows-gnu run --bin glasshome-proof

# 2) Android P0 APK (no Gradle):
bash app/android/build-apk.sh x86_64
#   -> app/android/build/x86_64/GlassHome-x86_64.apk
#   install + run:
adb install -r app/android/build/x86_64/GlassHome-x86_64.apk
adb shell am start -n com.glasshome/android.app.NativeActivity
adb logcat | grep -E "main::host|frame:|P0 glass|attached|attach failed"
```

## Emulator note (D5)

P0 was proven on **emulator-5554** (x86_64 AVD, API 36). Its "Vulkan"
backend is SwiftShader (CPU), so frame-rate (F10, ≥30/60 fps) and GPU
cost numbers are **not** representative of a real Adreno/Mali phone —
those measurements wait for the Xiaomi device (flagged in decisions.md D5).
