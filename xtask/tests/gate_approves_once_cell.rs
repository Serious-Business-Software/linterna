mod support;

use support::TempRepo;
use xtask::gate::checks::static_checks::{float_failures, unapproved_dependencies};

const MANIFEST: &str =
    "[package]\nname = \"core_crate\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\n";

fn unapproved(dependencies: &str) -> Vec<String> {
    let repo = TempRepo::new();
    repo.commit(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"core_crate\"]\nresolver = \"3\"\n",
        ),
        (
            "core_crate/Cargo.toml",
            &format!("{MANIFEST}{dependencies}"),
        ),
        ("core_crate/src/lib.rs", ""),
    ]);
    unapproved_dependencies(&repo.path).unwrap()
}

/// The core crates parse a font once on first use. Without the standard library there is no `OnceLock`, so
/// `once_cell`, which needs only `alloc` and atomics there, must pass the approved-dependency check.
#[test]
fn once_cell_is_an_approved_dependency() {
    let bad = unapproved(
        "once_cell = { version = \"1.21\", default-features = false, features = [\"race\", \"alloc\"] }\n",
    );
    assert!(bad.is_empty(), "{bad:?}");
}

/// Approving it opens the list to nothing else of the kind.
#[test]
fn another_lazy_cell_crate_is_still_refused() {
    let bad = unapproved("once_cell = \"1.21\"\nlazy_static = \"1\"\n");
    assert_eq!(bad.len(), 1, "{bad:?}");
    assert!(bad[0].contains("lazy_static"), "{bad:?}");
}

/// A handheld's processor is slow at double precision, so its renderer and runner are scanned for any float.
#[test]
fn the_one_bit_renderer_and_the_handheld_runner_are_scanned_for_floats() {
    let repo = TempRepo::new();
    let float = "pub const HALF: f64 = 0.5;\n";
    repo.commit(&[
        ("crates/render_mono/src/lib.rs", float),
        ("crates/handheld/src/lib.rs", float),
        ("crates/render_core/src/lib.rs", float),
    ]);
    let mut found = float_failures(&repo.path);
    found.sort();
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        found[0].starts_with("crates/handheld/src/lib.rs:1"),
        "{found:?}"
    );
    assert!(
        found[1].starts_with("crates/render_mono/src/lib.rs:1"),
        "{found:?}"
    );
}
