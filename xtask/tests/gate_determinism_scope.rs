mod support;

use support::TempRepo;
use xtask::Tier;
use xtask::gate::checks::determinism::skip_reason;

/// A repository with a base commit holding docs, sim source and a lockfile; returns it and the base sha.
fn base() -> (TempRepo, String) {
    let repo = TempRepo::new();
    let sha = repo.commit(&[
        ("docs/LOG.md", "# Log\n"),
        ("crates/sim/src/lib.rs", "pub fn f() {}\n"),
        ("crates/render/src/lib.rs", "pub fn r() {}\n"),
        ("Cargo.lock", "# lock\n"),
        ("scenarios/a.json", "{}\n"),
    ]);
    (repo, sha)
}

#[test]
fn a_docs_only_change_skips_with_the_reason_and_the_changed_paths() {
    let (repo, parent) = base();
    let candidate = repo.commit(&[("docs/LOG.md", "# Log\nmore\n"), ("docs/NOTES.md", "x\n")]);
    let why = skip_reason(&repo.path, &parent, &candidate, Tier::Step);
    let why = why.expect("a docs-only change skips determinism");
    assert!(why.contains("no simulation inputs changed"), "{why}");
    assert!(why.contains("docs/LOG.md"), "{why}");
    assert!(why.contains("docs/NOTES.md"), "{why}");
}

#[test]
fn a_render_only_change_skips() {
    let (repo, parent) = base();
    let candidate = repo.commit(&[("crates/render/src/lib.rs", "pub fn r() { }\n")]);
    let why = skip_reason(&repo.path, &parent, &candidate, Tier::Step);
    assert!(why.is_some_and(|w| w.contains("crates/render/src/lib.rs")));
}

#[test]
fn a_change_to_sim_source_runs() {
    let (repo, parent) = base();
    let candidate = repo.commit(&[("crates/sim/src/lib.rs", "pub fn f() { }\n")]);
    assert_eq!(
        skip_reason(&repo.path, &parent, &candidate, Tier::Step),
        None
    );
}

#[test]
fn a_change_to_the_lockfile_runs() {
    let (repo, parent) = base();
    let candidate = repo.commit(&[("Cargo.lock", "# lock 2\n")]);
    assert_eq!(
        skip_reason(&repo.path, &parent, &candidate, Tier::Step),
        None
    );
}

#[test]
fn every_listed_input_runs() {
    let inputs = [
        "crates/fixed/src/lib.rs",
        "crates/replay/src/lib.rs",
        "crates/sim/Cargo.toml",
        "scenarios/b.json",
        "rust-toolchain.toml",
        "xtask/src/gate/checks/determinism.rs",
        "xtask/src/main.rs",
        "xtask/Cargo.toml",
        "Cargo.toml",
        ".cargo/config.toml",
    ];
    for path in inputs {
        let (repo, parent) = base();
        let candidate = repo.commit(&[("docs/LOG.md", "x\n"), (path, "changed\n")]);
        let got = skip_reason(&repo.path, &parent, &candidate, Tier::Step);
        assert_eq!(got, None, "{path} must run determinism");
    }
}

#[test]
fn a_deleted_sim_file_runs() {
    let (repo, parent) = base();
    repo.git(&["rm", "-q", "scenarios/a.json"]);
    repo.git(&["commit", "-q", "-m", "rm"]);
    let candidate = repo.git(&["rev-parse", "HEAD"]);
    assert_eq!(
        skip_reason(&repo.path, &parent, &candidate, Tier::Step),
        None
    );
}

#[test]
fn a_case_variant_of_a_sim_path_runs() {
    let (repo, parent) = base();
    let candidate = repo.commit(&[("Crates/Sim/src/extra.rs", "x\n")]);
    assert_eq!(
        skip_reason(&repo.path, &parent, &candidate, Tier::Step),
        None
    );
}

#[test]
fn the_full_tier_always_runs() {
    let (repo, parent) = base();
    let candidate = repo.commit(&[("docs/LOG.md", "# Log\nmore\n")]);
    assert_eq!(
        skip_reason(&repo.path, &parent, &candidate, Tier::Full),
        None
    );
}

#[test]
fn an_uncomputable_change_list_runs() {
    let (repo, parent) = base();
    let missing = "0123456789abcdef0123456789abcdef01234567";
    assert_eq!(skip_reason(&repo.path, &parent, missing, Tier::Step), None);
    let candidate = repo.commit(&[("docs/LOG.md", "y\n")]);
    let outside = std::env::temp_dir().join(format!("xtask-scope-none-{}", std::process::id()));
    std::fs::create_dir_all(&outside).unwrap();
    let got = skip_reason(&outside, &parent, &candidate, Tier::Step);
    std::fs::remove_dir_all(&outside).unwrap();
    assert_eq!(got, None);
}

#[test]
fn an_empty_change_list_runs() {
    let (repo, parent) = base();
    assert_eq!(skip_reason(&repo.path, &parent, &parent, Tier::Step), None);
}

#[test]
fn an_xtask_library_change_runs() {
    let (repo, parent) = base();
    let candidate = repo.commit(&[("xtask/src/lib.rs", "// x\n")]);
    assert_eq!(
        skip_reason(&repo.path, &parent, &candidate, Tier::Step),
        None
    );
}

#[test]
fn a_mix_of_render_and_sim_runs() {
    let (repo, parent) = base();
    let candidate = repo.commit(&[
        ("crates/render/src/lib.rs", "pub fn r() { }\n"),
        ("crates/sim/src/lib.rs", "pub fn f() { }\n"),
    ]);
    assert_eq!(
        skip_reason(&repo.path, &parent, &candidate, Tier::Step),
        None
    );
}

#[test]
fn a_non_ascii_path_runs() {
    let (repo, parent) = base();
    let candidate = repo.commit(&[("docs/caf\u{e9}.md", "x\n")]);
    assert_eq!(
        skip_reason(&repo.path, &parent, &candidate, Tier::Step),
        None
    );
}

#[test]
fn an_unlisted_path_runs() {
    let (repo, parent) = base();
    let candidate = repo.commit(&[("tools/new.rs", "x\n"), ("docs/a.md", "x\n")]);
    assert_eq!(
        skip_reason(&repo.path, &parent, &candidate, Tier::Step),
        None
    );
}

#[test]
fn markdown_and_game_crates_skip() {
    let (repo, parent) = base();
    let candidate = repo.commit(&[
        ("README.md", "x\n"),
        ("crates/app/src/main.rs", "x\n"),
        ("crates/game/src/lib.rs", "x\n"),
        ("crates/pong/src/lib.rs", "x\n"),
        ("crates/web/src/lib.rs", "x\n"),
    ]);
    let why = skip_reason(&repo.path, &parent, &candidate, Tier::Step);
    assert!(why.is_some_and(|w| w.contains("README.md") && w.contains("crates/web/src/lib.rs")));
}

#[test]
fn a_path_with_a_control_byte_runs() {
    let (repo, parent) = base();
    let candidate = repo.commit(&[("docs/a\tb.md", "x\n")]);
    assert_eq!(
        skip_reason(&repo.path, &parent, &candidate, Tier::Step),
        None
    );
    let candidate = repo.commit(&[("docs/c\u{1b}d.txt", "x\n")]);
    assert_eq!(
        skip_reason(&repo.path, &parent, &candidate, Tier::Step),
        None
    );
}

#[test]
fn markdown_is_safe_only_in_docs_and_at_the_root() {
    for path in [
        "crates/sim/README.md",
        "crates/sim/src/notes.md",
        "xtask/README.md",
        "scenarios/README.md",
        "notes/x.md",
    ] {
        let (repo, parent) = base();
        let candidate = repo.commit(&[(path, "x\n")]);
        let got = skip_reason(&repo.path, &parent, &candidate, Tier::Step);
        assert_eq!(got, None, "{path} must run determinism");
    }
    for path in ["CHANGELOG.md", "docs/deep/x.md", "docs/data.json"] {
        let (repo, parent) = base();
        let candidate = repo.commit(&[(path, "x\n")]);
        let got = skip_reason(&repo.path, &parent, &candidate, Tier::Step);
        assert!(got.is_some(), "{path} is safe");
    }
}

#[test]
fn a_manifest_in_a_safe_crate_runs() {
    for path in [
        "crates/game/Cargo.toml",
        "crates/web/Cargo.toml",
        "crates/render/Cargo.toml",
        "crates/app/cargo.toml",
        "crates/game/Cargo.lock",
        "crates/game/rust-toolchain.toml",
        "crates/app/.cargo/config.toml",
        "docs/.cargo/config",
    ] {
        let (repo, parent) = base();
        let candidate = repo.commit(&[("docs/LOG.md", "x\n"), (path, "[package]\n")]);
        let got = skip_reason(&repo.path, &parent, &candidate, Tier::Step);
        assert_eq!(got, None, "{path} must run determinism");
    }
}
