# GlassHome

An iOS-style Liquid Glass home screen for Android, built on
[rust-glass](https://github.com/MasterKPG/rust-glass) v0.4.0 + wgpu 30 —
execution plan in the handoff document (`glasshome_plan.pdf`), status
below.

**v0.2.0 is the first public release**: a release-signed, installable
universal APK (arm64-v8a + x86_64) with a 4-page first-run onboarding
that truthfully states every Android setting/permission involved. See
`docs/releases/v0.2.0.md` and the [GitHub
Releases](https://github.com/bunrat7/glass-home/releases) page.

## Status

| Phase | State | Notes |
|---|---|---|
| P0 surface spike | ✅ passed (emulator) | glass panel renders on-device; button tap fires the rust-glass click handler. See `docs/D1-gpu-backend.md` + `docs/evidence/` |
| P0 ≥30 fps | ⏳ deferred (D5) | needs a real Adreno/Mali phone; the emulator's SwiftShader path can't drive the swapchain (now tested via `-gpu host`) |
| v0.2.0 release | ✅ published | first installable release: signed universal APK + truthful onboarding. `docs/releases/v0.2.0.md` |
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

## Release builds (signed, universal)

```bash
bash app/android/build-apk.sh universal        # -> build/universal/GlassHome-universal.apk
# release-signed when GLASSHOME_KEYSTORE is set (kept outside the repo;
# passphrase in a sidecar file), otherwise debug-signed:
GLASSHOME_KEYSTORE=/path/to/glasshome-release.jks \
GLASSHOME_KEYSTORE_ALIAS=glasshome \
GLASSHOME_KEYSTORE_PASS=<pass> \
bash app/android/build-apk.sh universal
```

Cut a release: `bash scripts/release.sh` (build + sign + checksum +
tag + GitHub release). Release v0.2.0 notes: `docs/releases/v0.2.0.md`.

## Open decisions (need the human)

- **D5** — P0 was proven on the x86_64 *emulator* (SwiftShader Vulkan).
  The real target (Xiaomi HyperOS, Adreno/Mali, aarch64) still needs a
  device for the F10 frame-rate budget and the vulkan-on-real-ICD check.
  (The emulator's stock SwiftShader GPU now starves on Vulkan WSI —
  v0.2.0 was verified with `-gpu host`; see `docs/D1-gpu-backend.md`.)
- **D2/D3** — icon shape (squircle vs rounded-rect) is held for P3. D3
  is settled as app-only (no ROM work): GlassHome does not replace the
  launcher, and onboarding says exactly that.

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
