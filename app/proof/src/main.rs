//! P0 go/no-go proof, part 1: the rust-glass frame pipeline renders liquid
//! glass and reacts to synthesized taps, headlessly (no window).
//!
//! Mirrors the exact pipeline the Android host will run (see
//! rust-glass/crates/rust-glass/src/headless.rs and the showcase's
//! `--capture` pattern): run_ui -> image/text uploads -> renderer.render ->
//! device.poll -> apply_stats. The only difference on Android is the
//! swapchain target and where the input events come from.
//!
//! Run: `cargo run -p glasshome-proof -- <output_dir>`

use rust_glass::headless::Headless;
use rust_glass::input::Event;
use rust_glass::prelude::*;

struct Proof {
    presses: u32,
    button_rect: Option<Rect>,
}

impl Proof {
    fn new() -> Self {
        Self { presses: 0, button_rect: None }
    }
}

impl App for Proof {
    fn update(&mut self, ctx: &mut Context, _info: &FrameInfo) {
        let screen = ctx.screen;

        // Something colorful behind the glass, like the iOS home wallpaper.
        ctx.background()
            .gradient(screen, 0.0, Color::INDIGO, Color::ORANGE, vec2(0.5, 0.5));

        let panel = Rect::from_center_size(
            screen.center(),
            vec2(screen.width().min(360.0), 220.0),
        );
        Panel::new("main", panel).padding(22.0).show(ctx, |ui| {
            ui.heading("GlassHome P0");
            // Record the button's rect (the showcase's capture rig finds
            // widgets the same way) so the synthesized tap lands on it.
            let r = ui.prominent_button("Launch");
            self.button_rect = Some(r.rect);
            if r.clicked() {
                self.presses += 1;
            }
        });

        // A glass panel above another glass panel: glass bending glass is the
        // signature of the renderer working (nested captures + blur pyramid).
        let inner = panel.shrink(48.0);
        Panel::new("inner", Rect::from_center_size(
            inner.center() + vec2(0.0, 110.0),
            vec2(120.0, 64.0),
        ))
        .padding(12.0)
        .show(ctx, |ui| {
            ui.label(&format!("taps {}", self.presses));
        });
    }
}

fn main() -> Result<(), String> {
    let out_dir = std::env::args().nth(1).unwrap_or_else(|| "captures".into());
    std::fs::create_dir_all(&out_dir).map_err(|e| format!("mkdir {out_dir}: {e}"))?;

    // iPhone 15 logical size at 3x scale, like a real phone.
    let ppp = 3.0;
    let host_w = 390 * 3;
    let host_h = 844 * 3;

    let mut host = Headless::new(host_w, host_h, ppp)?;
    let mut app = Proof::new();
    app.setup(&mut host.ctx);

    // Let the panel's entrance spring settle.
    host.settle(&mut app, 2.0);
    let points = vec2(host_w as f32 / ppp, host_h as f32 / ppp);

    // --- Resting frame ---
    let resting = host.pixels();
    image::save_buffer(
        format!("{out_dir}/rest.png"),
        &resting,
        host_w,
        host_h,
        image::ColorType::Rgba8,
    )
    .map_err(|e| format!("save rest.png: {e}"))?;

    // --- Synthesized tap through the JNIShell-equivalent path:
    // Android touch frames are converted to Event in the host; here we feed
    // the same Event sequence a tap would produce. Target the button's
    // actual rect, as the showcase's capture rig finds widgets. ---
    let target = app
        .button_rect
        .map(|r| r.center())
        .unwrap_or_else(|| vec2(points.x / 2.0, points.y / 2.0));
    host.step(&mut app, 1.0 / 60.0, &[Event::PointerMoved(target)]);
    host.step(&mut app, 1.0 / 60.0, &[Event::PointerDown]);
    // The press state shows after the spring starts.
    let pressed = host.pixels();
    image::save_buffer(
        format!("{out_dir}/pressed.png"),
        &pressed,
        host_w,
        host_h,
        image::ColorType::Rgba8,
    )
    .map_err(|e| format!("save pressed.png: {e}"))?;
    host.step(&mut app, 1.0 / 60.0, &[Event::PointerUp]);
    host.settle(&mut app, 1.0);

    // --- Verdict ---
    let distinct = distinct_colors(&resting);
    let same = pressed == resting;
    println!("backend: {}", host.describe());
    println!("tap registered: {} (press count {})", app.presses > 0, app.presses);
    println!("press changed pixels: {}", !same);
    println!("distinct colors in resting frame: {distinct}");
    let gpu_ms = host.info.gpu.gpu_ms_last;
    let ui_ms = host.info.ui_ms;
    println!("last frame: ui {ui_ms:.2} ms, gpu {gpu_ms:?} ms");

    let ok = app.presses == 1 && !same && distinct > 4;
    if !ok {
        return Err(format!(
            "P0 PIPELINE FAIL: presses={} pressed_changed={} distinct={}",
            app.presses, !same, distinct
        ));
    }
    println!("P0 pipeline check PASSED — glass rendered, tap animated. Wrote {out_dir}/rest.png + pressed.png");
    Ok(())
}

/// Rough distinct-color histogram (bucketed) so a solid fill counts as 1.
fn distinct_colors(pixels: &[u8]) -> u32 {
    let mut set = std::collections::HashSet::new();
    for chunk in pixels.chunks(4) {
        set.insert((chunk[0] >> 2, chunk[1] >> 2, chunk[2] >> 2));
    }
    set.len() as u32
}
