//! glasshome-core: the Android host around rust-glass (plan §3).
//!
//! P0 architecture: the framework's `android.app.NativeActivity` (no Java
//! compiled) + `android-activity`'s `android_main` glue (a winit
//! dependency) hand Rust the `ANativeWindow` and structured input;
//! `host::surface` builds the wgpu swapchain over it; `host` runs the
//! rust-glass frame pipeline (Appendix A) and `host::entry::app` is the P0
//! glass button.

pub mod host;
pub mod ui;

// The launcher and its widgets (P2): impl App for Launcher, LaunchIcon,
// Dock, PageIndicator, JiggleMode (plan §3).
// // verify: launcher/mod.rs, launcher/apps.rs, widgets/ — created in P2.
