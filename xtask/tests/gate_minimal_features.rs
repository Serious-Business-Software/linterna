mod support;

use support::TempRepo;
use xtask::gate::checks::static_checks::minimal_feature_failures;

// Built from pieces so the protected check does not read these test strings as attributes.
const CFG_EXTRA: &str = concat!("#[cf", "g(feature = \"extra\")]");

const ROOT: &str = "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n";
const PKG: &str = "[package]\nname = \"gated\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[features]\ndefault = [\"extra\"]\nextra = []\n";
const TOOL: &str = "[package]\nname = \"tool\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[features]\ndefault = [\"extra\"]\nextra = []\n";
const PLAIN: &str = "[package]\nname = \"plain\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";

fn workspace(lib: &str) -> TempRepo {
    let repo = TempRepo::new();
    repo.commit(&[
        ("Cargo.toml", ROOT),
        ("crates/gated/Cargo.toml", PKG),
        ("crates/gated/src/lib.rs", lib),
        ("crates/plain/Cargo.toml", PLAIN),
        ("crates/plain/src/lib.rs", "pub fn p() {}\n"),
        ("crates/tool/Cargo.toml", TOOL),
        ("crates/tool/src/main.rs", "fn main() {}\n"),
        (
            "crates/gated/tests/t.rs",
            "#[test]\nfn t() {\n    gated::f();\n}\n",
        ),
    ]);
    repo
}

#[test]
fn a_crate_that_breaks_with_its_default_features_off_is_named() {
    let repo = workspace(&format!(
        "{CFG_EXTRA}\npub fn f() {{}}\npub fn g() {{ f() }}\n"
    ));
    let found = minimal_feature_failures(&repo.path);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("gated"), "{found:?}");
    assert!(found[0].contains("--no-default-features"), "{found:?}");
}

#[test]
fn shipped_code_that_builds_both_ways_reports_nothing_even_when_tests_need_defaults() {
    let repo = workspace(&format!(
        "{CFG_EXTRA}\npub fn f() {{}}\npub fn g() -> u32 {{ 1 }}\n"
    ));
    assert!(minimal_feature_failures(&repo.path).is_empty());
}
