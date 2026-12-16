//! What the user sees: first-run onboarding, then the preview home screen.
//!
//! This is deliberately *not* the launcher (that is P2, plan §3/§5). The
//! release APKs ship this shell so a user can install GlassHome, read what
//! works, and see exactly which Android settings (if any) they need to
//! touch. Today the answer is "none": the preview asks for no runtime
//! permissions and does not replace the system home screen (D3: app-only).
//!
//! Onboarding is shown once. Completion is persisted as a small marker file
//! in the app's internal data directory (`onboarded-v1`), so a reinstall
//! keeps it and a later preview can bump the marker name to re-onboard.

use std::path::PathBuf;

use rust_glass::app::{App, FrameInfo};
use rust_glass::context::Context;
use rust_glass::geometry::vec2;
use rust_glass::prelude::*;

/// Package version, mirrored in `app/android/AndroidManifest.xml`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

const PAGES: usize = 4;
/// Name of the marker file inside the app's internal data directory.
pub const MARKER: &str = "onboarded-v1";

/// The whole preview app: onboarding on first run, then a small home screen.
pub struct GlassHome {
    marker: Option<PathBuf>,
    onboarding: Option<Onboarding>,
}

struct Onboarding {
    page: usize,
}

impl GlassHome {
    /// `marker` is the file used to remember that onboarding was completed
    /// (`AndroidApp::internal_data_path()` on device). `None` means every
    /// launch re-shows onboarding.
    pub fn new(marker: Option<PathBuf>) -> Self {
        let onboarded = marker.as_ref().is_some_and(|p| p.is_file());
        if marker.is_none() {
            log::warn!("onboarding: no internal data path; the marker will not persist");
        }
        Self {
            marker,
            onboarding: (!onboarded).then(Onboarding::new),
        }
    }

    fn finish_onboarding(&mut self) {
        if let Some(path) = &self.marker {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Err(e) = std::fs::write(path, b"v1\n") {
                log::warn!("onboarding: could not write {}: {e}", path.display());
            }
        }
        self.onboarding = None;
        log::info!("onboarding: completed");
    }

    fn replay_onboarding(&mut self) {
        self.onboarding = Some(Onboarding::new());
        log::info!("onboarding: replay requested");
    }
}

impl App for GlassHome {
    fn update(&mut self, ctx: &mut Context, _info: &FrameInfo) {
        let screen = ctx.screen;
        // The iOS wallpaper stand-in from the P0 spike; P3 replaces it with
        // a real wallpaper (plan §P3).
        ctx.background()
            .gradient(screen.expand(64.0), 0.0, Color::INDIGO, Color::ORANGE, vec2(0.5, 0.5));

        let mut finish = false;
        let mut changed = false;
        if let Some(ob) = &mut self.onboarding {
            (finish, changed) = ob.show(ctx);
        }
        if finish {
            self.finish_onboarding();
            ctx.request_relayout();
            return;
        }
        // The page content is drawn before the navigation row that changes
        // it; re-run the frame so the new page is the one that gets shown.
        if changed {
            ctx.request_relayout();
            return;
        }
        if self.onboarding.is_none() && preview_home(ctx) {
            self.replay_onboarding();
            ctx.request_relayout();
        }
    }
}

impl Onboarding {
    fn new() -> Self {
        Self { page: 0 }
    }

    /// Draws the current page. Returns `(finished, page_changed)`. The caller
    /// must re-run the frame when `page_changed` is set: the page body above
    /// was drawn before the navigation row that advanced it.
    fn show(&mut self, ctx: &mut Context) -> (bool, bool) {
        let screen = ctx.screen;
        // A sheet that follows the display: insets 12 pt, max 400 pt wide so
        // the copy keeps a comfortable measure on tablets.
        let size = vec2(
            (screen.width() - 24.0).min(400.0),
            (screen.height() - 24.0).max(280.0),
        );
        let rect = Rect::from_center_size(screen.center(), size);

        // Draw from a local copy of the page: the closure below changes it
        // while the old page is still on screen.
        let mut page = self.page;
        let mut finish = false;
        let mut changed = false;
        Panel::new("onboarding", rect)
            .padding(24.0)
            .show(ctx, |ui| {
                ui.caption(&format!(
                    "GLASSHOME PREVIEW · v{VERSION} · STEP {} OF {PAGES}",
                    page + 1
                ));
                ui.space(6.0);
                ui.heading(PAGES_CONTENT[page]);
                ui.space(10.0);
                page_body(ui, page);

                // Push the dots + navigation to the bottom of the sheet.
                ui.space((ui.available_height() - 104.0).max(8.0));
                page_dots(ui, page);
                ui.space(10.0);

                ui.horizontal(|ui| {
                    if page > 0 && ui.button("Back").clicked() {
                        page -= 1;
                        changed = true;
                        log::info!("onboarding: page {} (back)", page + 1);
                    }
                    if page + 1 < PAGES {
                        if ui.button("Skip").clicked() {
                            finish = true;
                        }
                        if ui.prominent_button("Continue").clicked() {
                            page += 1;
                            changed = true;
                            log::info!("onboarding: page {}", page + 1);
                        }
                    } else if ui.prominent_button("Get started").clicked() {
                        finish = true;
                    }
                });
            });
        self.page = page;
        (finish, changed)
    }
}

/// Title for each onboarding page.
const PAGES_CONTENT: [&str; PAGES] = [
    "Welcome to GlassHome",
    "Real glass, real touch",
    "Nothing to grant",
    "You're all set",
];

fn page_body(ui: &mut Ui, page: usize) {
    match page {
        0 => {
            ui.label(
                "An iOS-style Liquid Glass experience for Android, rendered live by \
                 rust-glass on wgpu — on your device's GPU.",
            );
            ui.space(8.0);
            ui.secondary(
                "This developer preview shows the rendering engine and touch input. \
                 The app grid, dock and wallpaper tools come in later previews.",
            );
        }
        1 => {
            for line in [
                "• Live glass materials over a gradient backdrop",
                "• Press springs on every control",
                "• Bundled Inter typeface (no system fonts needed)",
                "• Rendering stops when nothing moves, to save battery",
            ] {
                ui.label(line);
            }
            ui.space(8.0);
            ui.secondary("No analytics, no background services, no network permission.");
        }
        2 => {
            ui.label(
                "GlassHome asks for no runtime permissions. It does not read your files, \
                 location, contacts, notifications or installed apps.",
            );
            ui.space(10.0);
            ui.strong("If Android asked you to allow installs");
            ui.label(
                "Your browser or file manager needed “Install unknown apps” to sideload \
                 this APK. You can turn that back off: Settings → Apps → Special app \
                 access → Install unknown apps.",
            );
            ui.space(10.0);
            ui.strong("A normal app, not a launcher");
            ui.label(
                "This preview does not replace your home screen and does not need to be \
                 set as the default home app. Open it from your app drawer.",
            );
        }
        _ => {
            ui.label(
                "Open GlassHome any time from your app drawer. New previews install over \
                 this version from the GitHub Releases page; your settings stay.",
            );
            ui.space(12.0);
            ui.secondary("github.com/bunrat7/glass-home/releases");
            ui.space(12.0);
            ui.label("Thanks for trying the glass.");
        }
    }
}

fn page_dots(ui: &mut Ui, page: usize) {
    let r = ui.allocate(vec2(ui.available_width(), 8.0));
    let step = 12.0;
    let start = r.center().x - (PAGES as f32 * step) / 2.0 + step / 2.0;
    let mut p = ui.painter();
    for i in 0..PAGES {
        let c = if i == page { Color::BLACK.fade(0.75) } else { Color::BLACK.fade(0.22) };
        let dot = Rect::from_center_size(vec2(start + i as f32 * step, r.center().y), vec2(6.0, 6.0));
        p.fill(dot, 3.0, c);
    }
}

/// The screen after onboarding. Returns `true` when the user asks to replay
/// onboarding.
fn preview_home(ctx: &mut Context) -> bool {
    let screen = ctx.screen;
    let mut replay = false;

    let card = Rect::from_center_size(
        screen.center() + vec2(0.0, -56.0),
        vec2((screen.width() - 32.0).min(380.0), 380.0),
    );
    Panel::new("home", card).padding(22.0).show(ctx, |ui| {
        ui.caption(&format!("GLASSHOME · v{VERSION} · DEVELOPER PREVIEW"));
        ui.space(6.0);
        ui.heading("Welcome");
        ui.space(8.0);
        ui.label("The glass pipeline is running on this device.");
        ui.space(6.0);
        ui.secondary(
            "Next previews: app grid, dock, wallpaper picker and jiggle mode. \
             This build is the rendering foundation.",
        );
        ui.space(14.0);
        ui.card(|ui| {
            ui.caption("COMING NEXT");
            ui.label("App grid · Dock · Wallpaper · Jiggle mode");
        });
        ui.space(14.0);
        if ui.prominent_button("Show onboarding again").clicked() {
            replay = true;
        }
    });

    // Placeholder dock from plan §P2 ("static glass bar, no magnification"):
    // purely decorative, and a preview of the glass the launcher is built on.
    let dock = Rect::from_center_size(
        vec2(screen.center().x, screen.max.y - 78.0),
        vec2(232.0, 68.0),
    );
    Panel::new("dock", dock).padding(12.0).show(ctx, |ui| {
        ui.horizontal_centered(|ui| {
            for icon in [Icon::Home, Icon::Grid, Icon::Photo, Icon::Music] {
                let tile = ui.allocate(vec2(44.0, 44.0));
                ui.painter().fill(tile, 13.0, Color::white(0.42));
                ui.painter().icon(tile.center(), 21.0, icon, Color::BLACK.fade(0.55));
            }
        });
    });

    replay
}
