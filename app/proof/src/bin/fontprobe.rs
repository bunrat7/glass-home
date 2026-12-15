//! F7 font-seam ground truth: replicate the *device* situation on the host.
//!
//! Device (Android): `TextEngine::new()` builds cosmic's `FontSystem` from a
//! fontdb database with **no system fonts** (Android has none cosmic can
//! open), then `add_font` (plan D4) loads bundled TTFs into that same db
//! via `db_mut().load_font_data`. This probe does exactly that with an
//! empty database (the host's system fonts are irrelevant) and reports the
//! *exact* family names fontdb registers and which one shapes.

use cosmic_text::{Attrs, Buffer, Family, FontSystem, Metrics, Shaping, Align};
use std::path::Path;

const FONTS: &[&str] = &[
    "Inter-Regular.ttf",
    "Inter-Medium.ttf",
    "Inter-SemiBold.ttf",
    "Inter-Bold.ttf",
];

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fonts");
    let mut bytes: Vec<Vec<u8>> = Vec::new();
    for n in FONTS {
        match std::fs::read(dir.join(n)) {
            Ok(b) => bytes.push(b),
            Err(e) => panic!("cannot read {n}: {e}"),
        }
    }

    // --- 1) Registered family names, from an EMPTY db (Android condition) ---
    let mut db = fontdb::Database::new();
    for b in &bytes {
        db.load_font_data(b.clone());
    }
    let faces: Vec<_> = db.faces().collect();
    println!("faces registered from empty db + 4 TTFs: {}", faces.len());
    let mut names: Vec<String> = Vec::new();
    for f in &faces {
        let fams: Vec<String> = f.families.iter().map(|x| x.0.as_str().to_string()).collect();
        println!("  face {}: families={:?}", f.id, fams);
        for s in fams {
            if !names.contains(&s) {
                names.push(s);
            }
        }
    }
    println!("distinct family names: {names:?}");

    // --- 2) Which family name actually shapes? ---
    let candidates: Vec<String> = {
        let mut v = names.clone();
        for extra in ["Inter", "Inter Regular", "Inter-Regular", "Inter Display", "InterVariable"] {
            if !v.iter().any(|x| x == extra) {
                v.push(extra.to_string());
            }
        }
        v
    };

    let mut db2 = fontdb::Database::new();
    for b in &bytes {
        db2.load_font_data(b.clone());
    }
    let mut fs = FontSystem::new_with_locale_and_db("en-US".into(), db2);
    let mut buf = Buffer::new(&mut fs, Metrics::new(16.0, 20.0));
    for name in &candidates {
        let attrs = Attrs::new().family(Family::Name(name));
        buf.set_text("P0 glass", &attrs, Shaping::Advanced, None::<Align>);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            buf.shape_until_scroll(&mut fs, false);
        }));
        println!(
            "  shape Family::Name({name:?}): {}",
            if r.is_ok() {
                "OK"
            } else {
                "PANICKED"
            }
        );
    }
}
