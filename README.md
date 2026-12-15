# GlassHome

An iOS-style Liquid Glass home screen for Android, built on
[rust-glass](https://github.com/MasterKPG/rust-glass) v0.4.0 + wgpu 30 —
execution plan in the handoff document (`glasshome_plan.pdf`), status
below. **P0 (surface spike) is PASSED on the x86_64 emulator** (2026-12-16).

## Status

| Phase | State | Notes |
|---|---|---|
| P0 surface spike | ✅ passed (emulator) | glass panel renders on-device; Launch button tap fires the rust-glass click handler. See `docs/D1-gpu-backend.md` + `docs/evidence/` |
| P0 ≥30 fps | ⏳ deferred (D5) | needs a real Adreno/Mali phone; SwiftShader reports no GPU timings |
| P1 host hardening | next | two-finger Scroll + momentum (F3/F9), rotation hot-plug, kill/resume budget, back-key confirm |
| P2–P5 | not started | launcher grid, iOS visual language, hardening, stretch |

## Layout

```
rust-glass/            # git clone of MasterKPG/rust-glass @ v0.4.0 + the fork patches
                       #   (patch: rust-glass-fork.patch, ~100 added lines, F8 policy < 500)
app/rust/              # glasshome-core cdylib — the Android host (host/{entry,surface,fonts}.rs)
app/proof/             # headless pipeline proof (run on desktop GPU) + fontprobe
app/fonts/             # Inter v4.1 TTFs + OFL license (D4 / F7)
app/android/           # P0 APK assembly: AndroidManifest.xml (NativeActivity) + build-apk.sh
docs/                  # decisions.md, D1-gpu-backend.md, evidence/ (screenshots + captures)
rust-glass-fork.patch  # the entire fork delta, applicable to pristine v0.4.0 (verified)
TOOLCHAIN.md           # exact toolchain pin + why MinGW+NDK, not MSVC/Gradle
```

## Building & running P0 (this machine)

```bash
bash app/android/build-apk.sh x86_64          # -> app/android/build/x86_64/GlassHome-x86_64.apk
adb install -r app/android/build/x86_64/GlassHome-x86_64.apk
adb shell am start -n com.glasshome/android.app.NativeActivity
adb logcat | grep -E "main::host|frame:|P0 glass|attached|attach failed"
```

On a real phone (aarch64): `bash app/android/build-apk.sh aarch64` and add
the `aarch64-linux-android` rustup target. Toolchain details: `TOOLCHAIN.md`.

## Open decisions (need the human)

- **D5** — P0 was proven on the x86_64 *emulator* (SwiftShader Vulkan).
  The real target (Xiaomi HyperOS, Adreno/Mali, aarch64) still needs a
  device for the F10 frame-rate budget and the vulkan-on-real-ICD check.
- **D2/D3** — icon shape (squircle vs rounded-rect) and launcher role are
  held for P3/P2; D3 defaults to app-only (no ROM work).

## Known device-side fixes (fork patches, all in `rust-glass-fork.patch`)

- F7: cosmic-text panics "no default font found" on Android (empty system
  font DB + shape-at-construction) → `Context::with_font_data` seeds the
  bundled Inter *before* that shape.
- D1: SwiftShader/emulator Vulkan reports `max_uniform_buffer_binding_size
  = 16384` (Vulkan spec min); wgpu 30's default wants 65536 → `Gpu::new`
  clamps to the adapter limit (safe: rust-glass's largest uniform buffer
  is 16384).
- F8: visibility seam (`run_ui`, `Gpu`/`Renderer`, paint types, `apply_stats`,
  …) widened `pub(crate)` → `pub`.
- arboard (desktop clipboard) has no Android backend → gated off, no-op
  facade on Android.
