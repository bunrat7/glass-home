//! Android host: owns Gpu, Renderer, Context and the wgpu swapchain
//! (plan §3 host/).
//!
//! This is the §3/Appendix A pipeline with the winit loop and offscreen
//! texture replaced by a wgpu swapchain over the `ANativeWindow` that
//! `android-activity` hands to `android_main`. `entry.rs` owns the loop;
//! this module is the per-frame state machine.
//!
//! The public seam is the fork patch (see docs/decisions.md): `run_ui`,
//! `Context::{paint, uploads, removed_images, apply_stats}`, `ImageUpload`,
//! and the now-public `gpu::{Gpu, Renderer}`.

pub mod entry;
pub mod fonts;
pub mod surface;

use std::time::Instant;

use android_activity::ndk::native_window::NativeWindow;
use rust_glass::app::{App, FrameInfo, FrameTimes, run_ui};
use rust_glass::context::Context;
use rust_glass::geometry::vec2;
use rust_glass::input::Event;

use crate::host::surface::Live;

/// The Android host: window-less counterpart of rust-glass's winit `Host`.
///
/// The app is passed per-frame (as in `headless.rs`), so the same host can
/// run the P0 stub or the P2+ launcher.
pub struct AndroidHost {
    pub ctx: Context,
    pub info: FrameInfo,
    start: Instant,
    last: Instant,
    was_animating: bool,
    live: Option<Live>,
    /// Physical size in pixels (from the `ANativeWindow`).
    pub size: (u32, u32),
    /// pixels-per-point (DPI / 160).
    pub ppp: f32,
}

impl AndroidHost {
    pub fn new() -> Self {
        log::debug!("host: new() begin");
        // F7 font seam: Android has no system fonts, and `TextEngine`'s
        // construction-time initial shape panics on an empty font
        // database ("no default font found", cosmic shape.rs:316). Seed
        // the Context with bundled Inter (D4) *before* that shape, via
        // the fork's `Context::with_font_data`.
        let mut ctx = Context::with_font_data(fonts::face_bytes());
        fonts::set_family(&mut ctx.text);
        let host = Self {
            ctx,
            info: FrameInfo::default(),
            start: Instant::now(),
            last: Instant::now(),
            was_animating: false,
            live: None,
            size: (0, 0),
            ppp: 1.0,
        };
        log::info!(
            "host: new() done (faces={}, family={})",
            host.ctx.text.face_count(),
            host.ctx.text.sans
        );
        host
    }

    /// Surface became (re)available (`InitWindow` / `Resume`).
    pub fn attach(
        &mut self,
        window: NativeWindow,
        w: u32,
        h: u32,
        ppp: f32,
    ) -> Result<(), String> {
        self.size = (w.max(1), h.max(1));
        self.ppp = ppp.max(1.0);
        self.live = Some(surface::create(window, self.size)?);
        self.was_animating = true; // first frame must render
        Ok(())
    }

    /// Surface gone (`TerminateWindow` / `Pause`): drop the swapchain,
    /// keep the Context and app state (plan §P1).
    pub fn detach(&mut self) {
        self.live = None;
    }

    /// Rotation / hot-plug resize: update the size; the next frame
    /// reconfigures the surface.
    pub fn resize(&mut self, w: u32, h: u32) {
        if (w, h) != self.size {
            self.size = (w.max(1), h.max(1));
            if let Some(live) = &mut self.live {
                live.config.width = self.size.0;
                live.config.height = self.size.1;
                live.surface.configure(&live.gpu.device, &live.config);
            }
            self.was_animating = true;
        }
    }

    /// Display density changed (`ConfigChanged`).
    pub fn set_ppp(&mut self, ppp: f32) {
        self.ppp = ppp.max(1.0);
    }

    pub fn size_points(&self) -> rust_glass::geometry::Vec2 {
        vec2(self.size.0 as f32, self.size.1 as f32) / self.ppp
    }

    /// One frame. Mirrors `headless.rs::step` with the winit loop and
    /// offscreen texture removed:
    /// poll -> apply_stats -> run_ui -> upload drain -> renderer.render ->
    /// present.
    ///
    /// Returns whether more frames are wanted (animating, pending repaint
    /// deadline, or stats in flight). When it returns `false` the caller
    /// blocks in `poll_events` — an idle home screen must cost ~0
    /// (plan §P1 / F10).
    pub fn frame<A: App>(&mut self, app: &mut A, events: &[Event]) -> bool {
        let Some(live) = self.live.as_mut() else {
            return false;
        };

        // Hot-plug resize (rotation): reconfigure, keep state.
        if (self.size.0, self.size.1) != (live.config.width, live.config.height) {
            live.config.width = self.size.0.max(1);
            live.config.height = self.size.1.max(1);
            live.surface.configure(&live.gpu.device, &live.config);
        }

        let now = Instant::now();
        let interval = if self.was_animating {
            let i = (now - self.last).as_secs_f32() * 1000.0;
            self.info.interval_ms = if self.info.interval_ms == 0.0 {
                i
            } else {
                self.info.interval_ms * 0.9 + i * 0.1
            };
            i
        } else {
            0.0
        };
        self.last = now;

        // Snapshot the values the UI step needs. Use direct field access
        // (disjoint from `self.live`); a method like `size_points()` would
        // borrow all of `self` and collide with `live` below.
        let size_points = vec2(self.size.0 as f32, self.size.1 as f32) / self.ppp;
        let ppp = self.ppp;
        let time = (now - self.start).as_secs_f64();

        // 1) UI: feed measurements first (they may change layout), then run
        //    the app. Same order as headless.rs / the winit Host.
        let stats = live.renderer.poll_stats();
        let _ = self.ctx.apply_stats(stats);
        let t0 = Instant::now();
        run_ui(&mut self.ctx, app, &self.info, size_points, ppp, time, events);
        let ui_ms = t0.elapsed().as_secs_f32() * 1000.0;
        let smooth = |old: f32, new: f32| if old == 0.0 { new } else { old * 0.9 + new * 0.1 };
        self.info.ui_ms = smooth(self.info.ui_ms, ui_ms);

        // 2) Image + text uploads (drain; identical to headless.rs lines
        //    ~55-63).
        for u in self.ctx.uploads.drain(..) {
            let id = live.renderer.add_image(u.w, u.h, &u.rgba);
            debug_assert_eq!(id, u.id);
        }
        for id in self.ctx.removed_images.drain(..) {
            live.renderer.remove_image(id);
        }
        live.renderer.upload_atlas(&mut self.ctx.text);

        // 3) Render to the swapchain view instead of the offscreen texture.
        let frame = match live.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) => t,
            wgpu::CurrentSurfaceTexture::Suboptimal(t) => {
                live.config.width = 0; // reconfigure on next frame
                t
            }
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                live.surface.configure(&live.gpu.device, &live.config);
                return true; // force a redraw next frame
            }
            _ => return false,
        };
        let enc_t0 = Instant::now();
        let view = frame.texture.create_view(&Default::default());
        live.renderer.render(&self.ctx.paint.data, &view, self.size.0, self.size.1);
        live.gpu.queue.present(frame);
        self.info.encode_ms = smooth(self.info.encode_ms, enc_t0.elapsed().as_secs_f32() * 1000.0);
        self.info.gpu = live.renderer.frame_stats;
        let last_t = FrameTimes {
            ui_ms,
            encode_ms: self.info.encode_ms,
            gpu_ms: self.info.gpu.gpu_ms_last,
            interval_ms: interval,
        };
        self.info.last = last_t;
        // FrameTimes::max is pub(crate) upstream; compute the 2-second
        // peak by hand (same fold the winit Host does).
        self.info.peak = FrameTimes {
            ui_ms: self.info.peak.ui_ms.max(last_t.ui_ms),
            encode_ms: self.info.peak.encode_ms.max(last_t.encode_ms),
            gpu_ms: match (self.info.peak.gpu_ms, last_t.gpu_ms) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (a, b) => a.or(b),
            },
            interval_ms: self.info.peak.interval_ms.max(last_t.interval_ms),
        };

        // 4) Idle detection (F10): stop the loop unless something still
        //    wants a frame.
        self.was_animating = self.ctx.wants_repaint();
        self.was_animating |= self
            .ctx
            .repaint_deadline()
            .is_some_and(|at| at <= time + 0.0001);
        self.was_animating |= live.renderer.stats_pending();
        self.was_animating
    }

    /// Seconds until the next requested repaint, when idling.
    pub fn idle_budget_secs(&self) -> Option<f64> {
        self.ctx.repaint_deadline()
    }

    pub fn gpu_description(&self) -> Option<String> {
        self.live.as_ref().map(|l| l.gpu.describe())
    }
}
