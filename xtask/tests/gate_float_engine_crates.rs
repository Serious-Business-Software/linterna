mod support;

use support::TempRepo;
use xtask::gate::checks::static_checks::float_failures;

/// The shapes and maps contract (SM0-1, fixed rule 1) widens the float scan from `fixed` and `sim` to every
/// crate that holds simulation geometry: `geom`, `physics`, `nav` and `world`, each scanned whole.
#[test]
fn float_scan_covers_engine_crates() {
    let repo = TempRepo::new();
    repo.commit(&[
        ("crates/geom/src/lib.rs", "pub fn a() -> f64 { 0.5 }\n"),
        (
            "crates/physics/src/solver.rs",
            "pub fn b() -> f32 { 1.0 }\n",
        ),
        ("crates/nav/src/mesh/inner.rs", "pub const C: f64 = 2.5;\n"),
        (
            "crates/world/src/import/geo.rs",
            "pub fn d(x: f32) -> f32 { x }\n",
        ),
        ("crates/fixed/src/lib.rs", "pub fn e() -> f64 { 3.0 }\n"),
        ("crates/sim/src/lib.rs", "pub fn f() -> f32 { 4.0 }\n"),
        ("crates/render/src/lib.rs", "pub fn g() -> f32 { 5.0 }\n"),
        ("crates/geom/tests/t.rs", "fn h() -> f64 { 6.0 }\n"),
    ]);
    let floats = float_failures(&repo.path);
    for file in [
        "crates/geom/src/lib.rs",
        "crates/physics/src/solver.rs",
        "crates/nav/src/mesh/inner.rs",
        "crates/world/src/import/geo.rs",
        "crates/fixed/src/lib.rs",
        "crates/sim/src/lib.rs",
    ] {
        assert!(
            floats.iter().any(|f| f.starts_with(&format!("{file}:1:"))),
            "{file} not flagged: {floats:?}"
        );
    }
    assert!(
        !floats.iter().any(|f| f.contains("crates/render/")),
        "{floats:?}"
    );
    assert!(!floats.iter().any(|f| f.contains("/tests/")), "{floats:?}");
}
