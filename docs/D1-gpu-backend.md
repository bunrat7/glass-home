# D1 — GPU backend outcome

**Decision: Vulkan first** (wgpu `vulkan` feature, already enabled in
rust-glass's manifest). GLES/ANGLE is the documented fallback.

## Target device (provisional — see `docs/decisions.md` D5)

| Property | Value |
|---|---|
| Device | emulator-5554 (x86_64 AVD, API 36) |
| CPU ABI | x86_64 (→ Rust target `x86_64-linux-android`) |
| Vulkan ICD | `ranchu` (`ro.hardware.vulkan`) |
| EGL ICD | `ranchu` (`ro.hardware.egl`) |
| Real-phone target | Xiaomi HyperOS (not attached to this dev box) |

## Verified against source (2026-12-16)

- **wgpu 30.0.2 Vulkan supports Android directly**:
  `wgpu-hal/src/vulkan/swapchain/native.rs` is the Android
  `vkCreateAndroidImageANDROID` swapchain; `vulkan/instance.rs` reads
  `android_sdk_version`. No EGL/ANGLE needed for the vulkan path.
- **Surface creation is winit-free on Android**: wgpu 30
  `Instance::create_surface(SurfaceTarget)` accepts raw-window-handle
  targets (`SurfaceTarget::DisplayAndWindow` / `Window`, or
  `SurfaceTargetUnsafe::RawHandle`), so a `SurfaceView`'s
  `ANativeWindow` wraps straight into a surface. Confirmed in
  `wgpu-30.0.2/src/api/surface.rs` (§290–402).
- **rust-glass's `Gpu::instance()`** (gpu/mod.rs:51) creates the instance
  with `wgpu::Backends::PRIMARY` — which for a fork built with the
  `vulkan` feature on Android is the Vulkan loader. No feature work
  required; the fork build just needs wgpu's features to stay
  `[vulkan]` (drop desktop-only `dx12`/`metal`? — they're
  platform-cfg'd and no-op on android; leave them, zero cost).
- **GLES fallback** (`gles` feature → `wgpu-hal/src/gles/egl.rs`) exists
  for the ranchu case if the vulkan loader fails on the emulator.

## Empirical results on the emulator (2026-12-16, P0 spike — PASSED)

Ran via a hand-rolled APK (aapt2 + a minimal placeholder dex + NDK clang
cross-compile + zipalign + apksigner; no Gradle, no cargo-mobile2 — see
TOOLCHAIN.md). `android.app.NativeActivity` loads `libmain.so`, whose
`ANativeActivity_onCreate` glue (the `android-activity` crate, already in
the tree via winit) starts Rust's `android_main`. No Java/Kotlin compiled.

- [x] **Adapter picked on emulator: `SwiftShader Device (LLVM 10.0.0)`
      via the wgpu `vulkan` backend** (logcat: `gpu: SwiftShader Device
      (LLVM 10.0.0) (Vulkan)`). The x86_64 AVD's Vulkan path resolves to
      SwiftShader, not the "ranchu" ICD.
- [x] **`Renderer` constructed: YES — after one fork patch** (see "Fixes
      applied" below): SwiftShader reports `max_uniform_buffer_binding_size
      = 16384` (the Vulkan spec minimum); wgpu 30's `Limits::default()`
      requires 65536, so `request_device` rejected it. Clamping to the
      adapter limit in `Gpu::new` is safe: rust-glass's largest uniform
      buffer is `MAX_PASSES * INFO_STRIDE = 64 * 256 = 16384`.
- [x] **Swapchain + first present: YES.** The P0 glass panel (gradient
      background + glass `Panel` + heading + prominent button) is
      composited on the emulator display (evidence:
      `docs/evidence/device-glass-panel.png` and
      `docs/evidence/device-after-tap.png`), and the in-app
      log `attached 1080x2400 @ 2.625 ppp`.
- [x] **Tappable glass button: YES.** Real `adb input tap` on the button
      → structured `MotionEvent` through `android-activity` → host
      converts px→pt (F3) → rust-glass hit-test → app handler logged
      `P0 glass button tapped on device`.
- [~] **≥ 30 fps while animating: DEFERRED to the real phone (D5).**
      The software renderer exposes no timestamp queries (`gpu_ms`
      reports `None`); UI cost measured at ~2 ms/frame on the emulator
      host, consistent with the F10 envelope. The 60 fps target needs a
      real Adreno/Mali device to measure.
- [x] **Failure observed / fallback taken:** two device-side failures
      found and fixed (both now fork patches, R1/R2 in decisions.md):
      1. `Gpu::new` uniform-buffer limit (above).
      2. **F7 font seam** — cosmic-text's construction-time shape panics
         "no default font found" on Android (fontdb 0.23 has no Android
         system-font branch; `Buffer::new` shapes at construction). Fixed
         by the fork patch `Context::with_font_data` /
         `TextEngine::with_font_data`, seeding bundled Inter (D4) *before*
         the initial shape. `add_font` alone is too late — recorded in
         decisions.md.

**Decision D1: Vulkan (wgpu `vulkan` feature, via wgpu 30 on the
emulator) is the working backend; no GLES/ANGLE fallback was needed on
the x86_64 AVD.** The GLES path remains the documented fallback for
devices where the Vulkan ICD misbehaves.

### Fixes applied to the fork (this spike)

| File | Patch | Why |
|---|---|---|
| `gpu/mod.rs` | `Gpu::new` clamps `max_uniform_buffer_binding_size` to `adapter.limits()` | Vulkan min = 16384; wgpu default 65536; rust-glass max need = 16384 |
| `text.rs` | `TextEngine::with_font_data(Vec<Vec<u8>>)`; `new()` delegates | F7: seed the font DB before the construction-time shape |
| `context.rs` | `Context::with_font_data(...)`; `new()` delegates | Same, at the Context level the host constructs |
| `app.rs` | `arboard` clipboard gated off Android (`clipboard` facade) | arboard has no Android backend |
| `lib.rs`, `paint.rs`, `context.rs` (fields), `app.rs::run_ui` | visibility widening (the host seam) | F2/Appendix A assumed these public |

Fork diff ≈ 160 changed lines (target < 500, plan §8).

## P0 host-side pipeline proof (2026-12-16, this dev box)

`app/proof` renders the exact Android-host pipeline (Appendix A) headlessly
via rust-glass `Headless` on the desktop GPU:

- **Backend picked: AMD Radeon 780M, Vulkan** (ranchu-equivalent iGPU path
  unneeded for the host check; the *emulator* check below still to run).
- Glass rendered: **2993 distinct colors** in the resting frame (refraction
  + blur pyramid active — glass-on-glass verified visually, `docs/evidence/host-rest.png`).
- Synthesized tap through the `Event` sequence
  (`PointerMoved -> PointerDown -> PointerUp`): **registered** —
  `presses == 1`, press frame pixel-differs from rest.
- Timings (host): **ui 0.12 ms, gpu 0.94 ms** — well inside the 16 ms
  60 fps budget (plan F10).

**Conclusion: the rust-glass frame pipeline is separable and functional.**
What remains for P0 is only proving the wgpu surface drives a real
`ANativeWindow` on the emulator — the Rust host (`app/rust`) and the Java
shell (`app/android`) are scaffolded and cross-compile via the NDK, no
winit.

## v0.2.0 on-device verification (2026-12-16)

### The emulator's default SwiftShader Vulkan path starves on WSI

With the AVD at its default GPU setting (gfxstream's in-process software
rendering), the P0 panel attached but **never received a rendered
frame**: logcat shows `request_device` succeeding against
`SwiftShader Device (LLVM 10.0.0)`, then nothing — no frame callbacks
completing. The swapchain is created, presents are submitted, but the
guest never gets a usable present:

- **Negative latency / present-mode tweaks:** tried switching
  `vkSurfaceFormat` and present modes on the gfxstream Vulkan ICD; no
  change — the starvation is on the guest side of the WSI boundary, not
  the app's present path.
- **gfxstream #227 hazard:** recreating the swapchain after the
  starvation hits (size/format change) trips the known gfxstream
  "swapchain recreate" bug (gfxstream issue #227) and takes the
  renderer down. So the failure mode is sticky, not recoverable in-app.

Conclusion: **the in-process SwiftShader Vulkan ICD is not a usable
Vulkan-WSI test rig for rust-glass.** It proved the surface/swapchain
*creation* path (P0 passed because the panel composited on the
*host-side* capture at the time), but continuous app-driven rendering
on the display requires a hardware GPU behind gfxstream.

### GLES fallback: infeasible on this emulator (recorded dead end)

Before giving up, the wgpu `gles` backend (SwiftShader's GL translator)
was tried as the documented fallback:

- The translator exposes only a **downlevel GLES 3.0 adapter**: no
  compute shaders, no storage buffers (SSBOs), and a
  `max_uniform_buffer_binding_size` cap of **16 KB**.
- `request_device` fails immediately:
  `Limit 'max_compute_workgroups_per_dimension' value 65535 is better
  than allowed 0` — rust-glass's glass pipeline needs compute + SSBOs;
  they simply do not exist on this adapter.
- The 16 KB uniform cap would have been survivable (the `Gpu::new`
  clamp already handles it); the missing compute/SSBOs are not.

All GLES experiments and temporary diagnostics were reverted; the tree
(`rust-glass/crates/rust-glass/Cargo.toml`, `gpu/mod.rs`,
`host/surface.rs`, `host/mod.rs`, `host/entry.rs`) is back to the
Vulkan-only configuration. **Vulkan stays the Android backend.**

### Working test rig: emulator with `-gpu host`

Relaunching the AVD with host GPU acceleration fixes everything:

```
emulator.exe -avd metube_test -no-window -no-audio -gpu host -no-boot-anim
```

- gfxstream now forwards to the **host's AMD Radeon 780M (Vulkan 1.4,
  integrated)** instead of in-process SwiftShader.
- Logcat: `main::host::entry: attached 1080x2400 @ 2.625 ppp;
  gpu: AMD Radeon(TM) 780M (Vulkan)` — the app attaches and renders
  live.
- Frames latch in ~1–2 s (vs the unusable starved path); the full
  onboarding flow, home screen, marker persistence and replay were all
  verified visually on this rig (evidence: `docs/evidence/onboarding-1..4.png`,
  `onboarding-done.png`, `onboarding-replay.png`, `home-0.2.0.png`).

**Updated D1 position: Vulkan first, confirmed end-to-end on the
emulator via the host GPU rig. The GLES fallback is infeasible on the
x86_64 emulator (no compute/SSBOs in the downlevel GL adapter); it
remains only as a theoretical fallback for devices whose Vulkan ICD
misbehaves but whose GL stack supports compute — no such emulator
configuration exists here.**

