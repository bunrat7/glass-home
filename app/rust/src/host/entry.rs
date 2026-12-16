//! `android_main` entry point + main loop (plan §3 host).
//!
//! The Activity is the framework's `android.app.NativeActivity`
//! (AndroidManifest.xml); `android-activity` (a winit dependency, already in
//! the tree) provides the `ANativeActivity_onCreate` glue that dlsym's this
//! cdylib and calls `android_main` on a dedicated native thread. No Java or
//! Kotlin is compiled for P0.
//!
//! Loop shape (plan §3: "The render loop runs on the Android main thread
//! (Choreographer vsync)"): `app.poll_events(None, ...)` blocks on the
//! native looper and wakes on input, lifecycle commands and config
//! changes. While the glass animates we run back-to-back frames (vsync
//! gated by the swapchain's `PresentMode::AutoVsync`); when
//! `ctx.wants_repaint()` goes false we block again — an idle home screen
//! costs ~0 CPU/GPU (F10).

use std::time::Duration;

use android_activity::input::{InputEvent, KeyAction, KeyEvent, Keycode, MotionAction, MotionEvent};
use android_activity::{AndroidApp, InputStatus, MainEvent, PollEvent};
use rust_glass::input::Event;

use crate::host::AndroidHost;

/// P0 stub app: one glass panel with a tappable prominent button — the
/// plan's P0 exit criterion, rendered through the Android pipeline.
/// P2 replaces this with `Launcher` (§3 launcher/).
mod app {
    use rust_glass::app::{App, FrameInfo};
    use rust_glass::context::Context;
    use rust_glass::prelude::*;

    pub struct P0;

    impl App for P0 {
        fn update(&mut self, ctx: &mut Context, _info: &FrameInfo) {
            let screen = ctx.screen;
            ctx.background()
                .gradient(screen.expand(64.0), 0.0, Color::INDIGO, Color::ORANGE, vec2(0.5, 0.5));
            let panel = Rect::from_center_size(screen.center(), vec2(320.0, 220.0));
            rust_glass::widgets::panel::Panel::new("main", panel)
                .padding(22.0)
                .show(ctx, |ui| {
                    ui.heading("GlassHome P0");
                    if ui.prominent_button("Launch").clicked() {
                        log::info!("P0 glass button tapped on device");
                    }
                });
        }
    }
}

/// `android-activity`'s Rust-ABI entry (native-activity feature).
///
/// Called on a dedicated native thread after `ANativeActivity_onCreate`;
/// may be called again after the Activity is recreated. All host state
/// lives in a local [`AndroidHost`] that dies with the Activity (P0 is
/// stateless across relaunches; P4 persists state via files, plan §P4).
#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    // Route `log::` to logcat. `android_main` may be called again after an
    // Activity recreate, so init-once (plan: P4 keeps this).
    static LOG_INIT: std::sync::Once = std::sync::Once::new();
    LOG_INIT.call_once(|| {
        let _ = android_logger::init_once(
            android_logger::Config::default().with_max_level(log::LevelFilter::Info),
        );
        // P0 diagnostics: a backtrace on any caught panic (the android-
        // activity glue catches panics in the poll callback and in
        // android_main; this hook shows where).
        let default_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            default_hook(info);
            let msg = info
                .payload()
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| info.payload().downcast_ref::<String>().cloned())
                .unwrap_or_default();
            let loc = info.location().map(|l| l.to_string()).unwrap_or_default();
            let bt = std::backtrace::Backtrace::capture().to_string();
            log::error!("PANIC-TRACE: {msg} at {loc}\n{bt}");
        }));
    });

    log::info!("GlassHome android_main started");

    let mut host = AndroidHost::new();
    let mut ui_app = app::P0;
    let mut events: Vec<Event> = Vec::new();
    let mut destroyed = false;

    let ppp_of = |app: &AndroidApp| -> f32 {
        app.config()
            .density() // DPI (160 = mdpi)
            .map(|dpi| (dpi as f32 / 160.0).max(1.0))
            .unwrap_or(1.0)
    };

    loop {
        // Block on the native looper; wakes on input / lifecycle / config.
        app.poll_events(Some(Duration::from_millis(500)), |ev| {
            if let PollEvent::Main(m) = ev {
                match m {
                    MainEvent::InitWindow { .. } => {
                        if let Some(nw) = app.native_window() {
                            let w = nw.width().max(1) as u32;
                            let h = nw.height().max(1) as u32;
                            let ppp = ppp_of(&app);
                            match host.attach(nw, w, h, ppp) {
                                Ok(()) => {
                                    log::info!(
                                        "attached {w}x{h} @ {ppp} ppp; gpu: {}",
                                        host.gpu_description().unwrap_or_default()
                                    )
                                }
                                Err(e) => log::error!("attach failed: {e}"),
                            }
                        }
                    }
                    MainEvent::TerminateWindow { .. } => {
                        host.detach();
                    }
                    MainEvent::WindowResized { .. } => {
                        if let Some(nw) = app.native_window() {
                            host.resize(nw.width().max(1) as u32, nw.height().max(1) as u32);
                        }
                    }
                    MainEvent::RedrawNeeded { .. } => {}
                    MainEvent::ContentRectChanged { .. } => {}
                    MainEvent::GainedFocus => events.push(Event::Focus(true)),
                    MainEvent::LostFocus => events.push(Event::Focus(false)),
                    MainEvent::InputAvailable => drain_input(&app, &mut events, host.ppp),
                    MainEvent::ConfigChanged { .. } => host.set_ppp(ppp_of(&app)),
                    MainEvent::LowMemory => log::warn!("LowMemory"),
                    MainEvent::Pause => {
                        // P0: release the swapchain on pause (plan §P1);
                        // re-acquire on Resume within 500 ms.
                        host.detach();
                    }
                    MainEvent::Resume { .. } => {
                        if let Some(nw) = app.native_window() {
                            let w = nw.width().max(1) as u32;
                            let h = nw.height().max(1) as u32;
                            let ppp = ppp_of(&app);
                            if let Err(e) = host.attach(nw, w, h, ppp) {
                                log::error!("resume attach failed: {e}");
                            }
                        }
                    }
                    MainEvent::Destroy => destroyed = true,
                    // Non-exhaustive enum: the catch-all is mandatory.
                    _ => {}
                }
            }
        });

        if destroyed {
            log::info!("android_main: Destroy — returning");
            break;
        }

        // One frame; then back-to-back frames until the glass settles
        // (vsync-gated). Idle afterwards: loop blocks in poll_events.
        let mut keep = host.frame(&mut ui_app, &events);
        events.clear();
        let mut n = 0;
        while keep {
            keep = host.frame(&mut ui_app, &[]);
            n += 1;
            if n > 600 {
                log::warn!("frame: settle loop hit 600 frames; breaking (should have settled)");
                break;
            }
        }
        // P0 fps readout (exit criterion: ≥30 fps while animating, F10).
        // The frame timings live in `host.info`; log the last-frame and
        // smoothed numbers when the loop was animating. `debug!` so the
        // normal logcat stays quiet; the P0 spike was traced at Info.
        if n > 0 || keep {
            log::debug!(
                "frame: settled after {n} extra frame(s); last={:?} ui={:.2}ms gpu={:?}ms",
                host.info.last.gpu_ms,
                host.info.ui_ms,
                host.info.gpu.gpu_ms_last,
            );
        }
    }
}

/// Pull every queued input event and translate it to rust-glass `Event`s.
///
/// F3: the host owns the physical-pixel -> point conversion
/// (`x/ppp`, where `ppp` is pixels-per-point from the display density).
/// Two-finger scroll and momentum are P1 aggregates (host-side, plan §P1).
fn drain_input(app: &AndroidApp, events: &mut Vec<Event>, ppp: f32) {
    let Ok(mut iter) = app.input_events_iter() else {
        log::warn!("drain_input: no input iterator");
        return;
    };
    let mut n = 0usize;
    iter.next(|ev: &InputEvent<'_>| {
        n += 1;
        match ev {
            InputEvent::MotionEvent(m) => {
                push_motion(m, events, ppp);
                InputStatus::Handled
            }
            InputEvent::KeyEvent(k) => {
                push_key(k, events);
                InputStatus::Handled
            }
            // Text/IME: NativeActivity has no IME (P4/P2 concern).
            _ => InputStatus::Unhandled,
        }
    });
    log::debug!("drain_input: {n} event(s) @ {ppp} ppp");
}

/// A `MotionEvent` -> rust-glass `Event` sequence, primary pointer only
/// (P1: two-finger `Scroll` aggregation, plan §P1). Positions are divided
/// by `ppp` to convert physical pixels to points (F3).
fn push_motion(m: &MotionEvent, out: &mut Vec<Event>, ppp: f32) {
    let idx = m.pointer_index();
    let p = m.pointer_at_index(idx);
    let x = p.x() / ppp;
    let y = p.y() / ppp;
    match m.action() {
        MotionAction::Down => {
            log::debug!("push_motion: down at ({x:.0}, {y:.0}) pt");
            out.push(Event::PointerMoved(rust_glass::geometry::vec2(x, y)));
            out.push(Event::PointerDown);
        }
        MotionAction::Move => out.push(Event::PointerMoved(rust_glass::geometry::vec2(x, y))),
        MotionAction::Up => {
            log::debug!("push_motion: up");
            out.push(Event::PointerUp);
        }
        MotionAction::Cancel => {
            out.push(Event::PointerUp);
            out.push(Event::PointerLeft);
        }
        // PointerDown/PointerUp (second finger): P1 (two-finger scroll).
        _ => {}
    }
}

/// A key `KeyEvent` down-edge -> rust-glass `Event` (plan P1 key list;
/// Back is consumed by the framework's NativeActivity, not forwarded).
fn push_key(k: &KeyEvent, out: &mut Vec<Event>) {
    if k.action() != KeyAction::Down {
        return;
    }
    // Drop Android auto-repeat downs (held key re-fires with
    // repeat_count > 0).
    // // verify: android-activity 0.6.1 KeyEvent has no flags() accessor;
    // // key long-press (F3 SecondaryDown) is wired in P1 via
    // // repeat_count/press-time heuristics.
    if k.repeat_count() > 0 {
        return;
    }
    if let Some(ev) = key_to_event(k.key_code()) {
        out.push(ev);
    }
}

/// `android-activity` `Keycode` -> rust-glass `Event::Key` (lowercase
/// chars, per input.rs).
fn key_to_event(code: Keycode) -> Option<Event> {
    use rust_glass::input::Key;
    let k = match code {
        Keycode::DpadCenter => Key::Enter,
        Keycode::Enter => Key::Enter,
        Keycode::Tab => Key::Tab,
        Keycode::Space => Key::Space,
        Keycode::Del => Key::Backspace,
        Keycode::DpadUp => Key::Up,
        Keycode::DpadDown => Key::Down,
        Keycode::DpadLeft => Key::Left,
        Keycode::DpadRight => Key::Right,
        Keycode::A => Key::Char('a'),
        Keycode::B => Key::Char('b'),
        Keycode::C => Key::Char('c'),
        Keycode::D => Key::Char('d'),
        Keycode::E => Key::Char('e'),
        Keycode::F => Key::Char('f'),
        Keycode::G => Key::Char('g'),
        Keycode::H => Key::Char('h'),
        Keycode::I => Key::Char('i'),
        Keycode::J => Key::Char('j'),
        Keycode::K => Key::Char('k'),
        Keycode::L => Key::Char('l'),
        Keycode::M => Key::Char('m'),
        Keycode::N => Key::Char('n'),
        Keycode::O => Key::Char('o'),
        Keycode::P => Key::Char('p'),
        Keycode::Q => Key::Char('q'),
        Keycode::R => Key::Char('r'),
        Keycode::S => Key::Char('s'),
        Keycode::T => Key::Char('t'),
        Keycode::U => Key::Char('u'),
        Keycode::V => Key::Char('v'),
        Keycode::W => Key::Char('w'),
        Keycode::X => Key::Char('x'),
        Keycode::Y => Key::Char('y'),
        Keycode::Z => Key::Char('z'),
        _ => return None,
    };
    Some(Event::Key(k))
}
