# GlassHome — decisions

Per plan §6, the agent stops at each D# flag and records the answer here.

## D5 — Target device (blocks P0)

**Answer recorded (provisional):** no physical Xiaomi device is attached to this
machine. The available target is **emulator-5554**: API 36, `x86_64` ABI,
`ranchu` GPU, density-reported via `ro.sf.lcd_density`.

- Vulkan: `ro.hardware.vulkan` = `ranchu` (Google's emulator Vulkan ICD,
  software-ish GPU with a Vulkan 1.x surface).
- EGL: `ro.hardware.egl` = `ranchu`.
- Consequence: on x86_64 the Rust target must be `x86_64-linux-android`
  (aarch64 is only for real phones).
- **Status: PROVISIONAL — flagged to human.** If the real Xiaomi phone should
  be the P0 target, P0's device tests must move to that machine; everything
  below (code, fork, host) is device-agnostic and stays as-is.

## D1 — GPU backend (vulkan first, gles fallback)

**Decision taken (default, pending P0 spike):** Vulkan first.
Findings that pin this choice:
- rust-glass's `Gpu::instance()` (gpu/mod.rs:51) creates the wgpu instance with
  `wgpu::Backends::PRIMARY` and relies on wgpu's **compile-time features** to
  select the backend. rust-glass's Cargo.toml enables `vulkan` (and dx12/metal
  for desktop), so a fork build for Android gets the **Vulkan loader**
  out of the box — no extra feature wiring needed for the vulkan path.
- wgpu 30.0.2 (from the lockfile) exposes surface creation through
  `Instance::create_surface(SurfaceTarget)` with a
  `raw_window_handle`-based `SurfaceTarget` / `SurfaceTargetUnsafe::RawHandle`
  (wgpu src/api/surface.rs:290-402). For Android, the SurfaceView's
  `ANativeWindow` is wrapped as a `raw-window-handle` `AndroidNativeWindow`
  — no winit involved. This is exactly the "swapchain instead of offscreen
  texture" seam F2/Appendix A describe.
- The gles fallback path (ANGLE/EGL, `gles` feature) is the documented
  fallback if the emulator's ranchu Vulkan ICD misbehaves.

**Status:** recorded; verified empirically on-device in P0 (see
`docs/D1-gpu-backend.md` — to be filled by the spike run).

## D4 — Font (Inter vs another OFL)

**Decision taken (default):** Inter v4.1 (OFL, `app/fonts/Inter-*.ttf`,
family name verified as `"Inter"` via fontdb 0.23 + a host fontprobe).

**Correction to the plan (§2 F7):** the plan said "confirm the
font-loading seam in P1" via the public `add_font`. On-device testing
proved **`add_font` alone is not enough**: cosmic-text's `Buffer::new`
performs a shape *at construction time*, and on Android `fontdb` 0.23's
`load_system_fonts` is a no-op (no Android branch → empty database), so
`TextEngine::new()` panics with "no default font found" (cosmic shape.rs:316)
**before** any `add_font` call can run. The F7-sanctioned "small patch to
the fork" was therefore needed:

- `text.rs`: `TextEngine::with_font_data(Vec<Vec<u8>>)` seeds the font
  database *before* the FontSystem/Buffer are built; `new()` delegates.
- `context.rs`: `Context::with_font_data(...)`; `new()` delegates.
- Host (`app/rust/src/host/fonts.rs`): `face_bytes()` (bundled Inter) +
  `set_family()` (point `sans`/`mono` at "Inter").

Verified on device: `host: new() done (faces=4, family=Inter)` and the
panic gone.

## R2 outcome (font/clipboard API gaps — RESOLVED, 2026-12-16)

- **Fonts:** see D4 above (fork patch `with_font_data`).
- **Clipboard:** `arboard` has no Android backend → `cfg(not(target_os =
  "android"))` gate + `clipboard` facade in `app.rs` (~30 lines). On
  Android the shell owns the clipboard (P4).
- **winit still compiles for Android** (R2's "no-op or feature-gated"
  prediction held) — no need to gate `mod app`.

## D2 / D3

D3 settled as **app-only** (no ROM work): GlassHome does not replace the
launcher; onboarding says exactly that. D2's rounded-rect default is held
until P3.

## D1 resolution — emulator Vulkan WSI starvation, GLES dead end, `-gpu host` rig

Recorded 2026-12-16 after the v0.2.0 on-device verification run:

- The AVD's default GPU setting (gfxstream in-process SwiftShader) **cannot
  drive a wgpu Vulkan swapchain for continuous rendering**: the surface
  attaches but no frames ever present (SwiftShader's Vulkan WSI path
  starves; negative-latency/present-mode tweaks don't help, and
  swapchain-recreate trips gfxstream #227 and takes the renderer down).
- The documented **GLES fallback is infeasible on this emulator**: the
  SwiftShader GL translator exposes only a downlevel GLES 3.0 adapter —
  no compute, no SSBOs, 16 KB uniform cap — and `request_device` rejects
  it (`max_compute_workgroups_per_dimension` 65535 vs allowed 0). All
  GLES experiments and temp diagnostics were reverted; the tree is
  Vulkan-only again.
- **The working test rig is the emulator launched with `-gpu host`**:
  gfxstream then uses the host's AMD Radeon 780M (Vulkan 1.4), the app
  attaches and renders live (`gpu: AMD Radeon(TM) 780M (Vulkan)` in
  logcat). All visual evidence for v0.2.0 was captured on this rig.
  Never kill/relaunch that emulator without user consent; stop both
  `emulator.exe` and `qemu-system-x86_64-headless.exe` when stopping it.

Full detail and evidence links: `docs/D1-gpu-backend.md` §"v0.2.0
on-device verification".

## R1 outcome (recorded 2026-12-16, before the device run)

The plan's top risk — "wgpu 30 Android surface on real hardware
misbehaves" — was attacked at the compile layer first:

- **The entire dependency tree (wgpu 30.0.2 + rust-glass + winit +
  accesskit + cosmic-text + jni 0.21) cross-compiles for
  x86_64-linux-android** with NDK 27.2.12479018 clang + the GNU host
  toolchain (MinGW links the host build scripts; MSVC is not needed).
- Two bounded fork-patch items beyond the visibility seam (§8 F8):
  1. `arboard` (desktop clipboard) has no Android backend → gated to
     `cfg(not(target_os = "android"))` with a `clipboard` facade in
     `app.rs` (~30 lines). On Android the shell owns the clipboard.
  2. `winit`'s Android backend compiles but requires the
     `android-activity` crate's `native-activity` feature, enabled in
     the final binary (glasshome-core enables it; no native-activity
     entry point is used — Kotlin owns the Activity).
- **The cdylib builds and ships on the emulator** — see "P0 on-device
  result" below.
  (Note: that R1 snapshot was written mid-pivot, when the bridge was a
  hand-rolled JNI+SurfaceView. The final P0 architecture is
  `NativeActivity` + `android_main`, so the "8 JNI symbols" above were
  superseded by the `android_main` entry point + `android-activity`
  glue — see "P0 on-device result".)

Fork diff now ≈ 160 changed lines (visibility + clipboard gating +
`with_font_data` + uniform-limit clamp) — still under the 500-line
policy.

## P0 on-device result (2026-12-16) — PASSED on the x86_64 emulator

Architecture settled on the **winit-native path**: `android.app.
NativeActivity` (framework class, zero compiled Java) + the
`android-activity` crate (already in the tree via winit) provides
`ANativeActivity_onCreate`, which dlsym's `libmain.so` and calls Rust's
`android_main(app: AndroidApp)`. It hands the `ANativeWindow`
(`app.native_window()`) and structured `InputEvent`s directly — strictly
more robust than the first-attempt hand-rolled JNI+SurfaceView bridge,
which dead-ended on getting `ANativeWindow*` out of Java's `Surface`.

Verified on emulator-5554 (API 36, x86_64, SwiftShader Vulkan):
- `libmain.so` loads, `android_main` runs, wgpu surface over the
  `ANativeWindow` attaches (`attached 1080x2400 @ 2.625 ppp`).
- The P0 glass panel (gradient + glass `Panel` + heading + prominent
  button) is **composited on the device display**.
- A real `adb input tap` on the button → structured `MotionEvent` →
  host px→pt conversion (F3) → rust-glass hit-test → app handler:
  **`P0 glass button tapped on device`** logged.
- Two device-only blockers found and fixed as fork patches (see
  `docs/D1-gpu-backend.md` "Fixes applied"): F7 font seam
  (`with_font_data`) and the Vulkan uniform-buffer limit clamp.
- **≥30 fps while animating is deferred to the real phone (D5)** — the
  software renderer reports no timestamp queries, so frame-rate budget
  (F10) needs an Adreno/Mali device to measure.

## Plan-vs-reality corrections (verified against pinned revision)

The plan §2 claims were re-verified on 2026-12-16 against the checked-out
v0.4.0. Two corrections that change P0/P1 work:

1. **F4 / Appendix A assumed `run_ui`, `apply_stats`, `Gpu`, `Renderer`,
   `Context::uploads`, `Context::removed_images`, `Context::paint`,
   `ImageUpload` were public. They are `pub(crate)` at v0.4.0.**
   The fork now carries a minimal visibility patch (≈20 changed lines,
   well under the 500-line policy) exposing exactly the host seam:
   `app.rs::run_ui`, `context.rs::{apply_stats, paint, uploads,
   removed_images, ImageUpload}`, `paint.rs::{DrawData, Paint, Cmd,
   LayerList, ShapeInst, MaskInst, GShapeInst, GlassInst}`,
   `gpu` module. This is the F8-sanctioned "small fork patch" — justified
   line-by-line by the host's needs.
2. **The winit host must not be the Android host (F1 confirmed).** `run`
   and `app.rs`'s `Live` struct are winit-bound; on Android the crate must
   compile *without* running them. `winit`/`accesskit`/`arboard` still
   build for Android (they're no-ops or feature-gated per-platform), so no
   Cargo.toml surgery is strictly required — but the proof-of-concept
   should confirm that. If winit fails on Android, the fork patch set grows
   by gating `mod app;` (or just the `run` fn) — a known, bounded risk.
