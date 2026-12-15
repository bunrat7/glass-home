//! Bundled fonts (plan D4: Inter, OFL).
//!
//! **F7 font seam.** `TextEngine`'s construction performs an initial text
//! shape, and on Android `fontdb`'s `load_system_fonts` is a no-op
//! (no Android branch, empty database) — so the very first shape reaches
//! the shaper with zero faces and panics ("no default font found",
//! cosmic-text shape.rs:316). This was hit on-device at 03:12 on 2026-12-16.
//!
//! The fix is the F7-sanctioned small fork patch:
//! `TextEngine::with_font_data` / `Context::with_font_data` (text.rs,
//! context.rs) seed the database with bundled font bytes *before* that
//! initial shape. The family name "Inter" is what fontdb 0.23 registers
//! for these TTFs (host-verified against an empty database, matching
//! Android's no-system-fonts condition: `app/proof` fontprobe).
//!
//! No `catch_unwind` probing anywhere — a failing shape would abort the
//! cdylib under the device panic strategy instead of being caught.

/// Inter v4.1 static faces (app/fonts, OFL — see Inter-OFL.txt). The
/// family name is "Inter"; the weights let rust-glass's `Weight` styles
/// (regular / medium / semibold heading / bold) match real glyphs instead
/// of synthetically obliquing one face.
const INTER: &[&[u8]] = &[
    include_bytes!("../../../fonts/Inter-Regular.ttf"),
    include_bytes!("../../../fonts/Inter-Medium.ttf"),
    include_bytes!("../../../fonts/Inter-SemiBold.ttf"),
    include_bytes!("../../../fonts/Inter-Bold.ttf"),
];

/// The TTF bytes, for `Context::with_font_data` (must run *before* the
/// text engine's construction-time shape).
pub fn face_bytes() -> Vec<Vec<u8>> {
    INTER.iter().map(|f| f.to_vec()).collect()
}

/// The family fontdb 0.23 registers these faces under (fontprobe-verified).
pub const FAMILY: &str = "Inter";

/// Point the engine's interface families at the bundled face. Called
/// after `with_font_data` construction; also covers the generic
/// "monospace" (a monospace `TextStyle` otherwise resolves to the
/// platform fallback, which on Android is nothing).
pub fn set_family(engine: &mut rust_glass::text::TextEngine) {
    engine.sans = FAMILY.into();
    engine.mono = FAMILY.into();
}
