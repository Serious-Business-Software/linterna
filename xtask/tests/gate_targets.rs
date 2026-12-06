mod support;
use support::TempRepo;
use xtask::gate::checks::targets::target_violations;

const ROOT: &str = "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n";
const PKG: &str = "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";

fn base(repo: &TempRepo) -> String {
    repo.commit(&[
        ("Cargo.toml", ROOT),
        ("crates/a/Cargo.toml", PKG),
        ("crates/a/src/lib.rs", "pub fn f() {}\n"),
        (
            "crates/a/tests/steer.rs",
            "#[test]\nfn t() { assert_eq!(1, 1); }\n",
        ),
    ])
}

fn targets(repo: &TempRepo, parent: &str, files: &[(&str, &str)]) -> Vec<String> {
    let candidate = repo.commit(files);
    target_violations(&repo.path, parent, &candidate, &[]).unwrap()
}

fn mentions(found: &[String], word: &str) {
    assert!(
        found.iter().any(|v| v.contains(word)),
        "expected {word:?} in {found:?}"
    );
}

#[test]
fn an_untouched_workspace_has_no_target_violations() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let found = targets(
        &repo,
        &parent,
        &[("crates/a/tests/more.rs", "#[test]\nfn m() {}\n")],
    );
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_top_level_lib_table_that_moves_the_library_root_is_caught() {
    for line in [
        "lib.path = \"extra/lib.rs\"\n",
        "lib = { path = \"extra/lib.rs\" }\n",
    ] {
        let repo = TempRepo::new();
        let parent = base(&repo);
        let manifest = format!("{line}{PKG}");
        let found = targets(
            &repo,
            &parent,
            &[
                ("crates/a/Cargo.toml", &manifest),
                ("crates/a/extra/lib.rs", "pub fn f() {}\n"),
            ],
        );
        mentions(&found, "a:lib:a");
    }
}

#[test]
fn a_test_target_redirected_to_an_empty_file_is_caught() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let manifest = format!("{PKG}\n[[\"test\"]]\nname = \"steer\"\npath = \"extra/empty.rs\"\n");
    let candidate = repo.commit(&[
        ("crates/a/Cargo.toml", &manifest),
        ("crates/a/extra/empty.rs", "\n"),
    ]);
    let found = target_violations(&repo.path, &parent, &candidate, &[]).unwrap();
    mentions(&found, "a:test:steer");
}

#[test]
fn an_escaped_key_that_switches_off_test_discovery_is_caught() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let manifest = format!("{PKG}\"auto\\u0074ests\" = false\n");
    let candidate = repo.commit(&[("crates/a/Cargo.toml", &manifest)]);
    mentions(
        &target_violations(&repo.path, &parent, &candidate, &[]).unwrap(),
        "a:test:steer",
    );
}

#[test]
fn a_new_member_a_build_script_or_a_lib_outside_src_is_caught() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let member = "[package]\nname = \"b\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    let found = targets(
        &repo,
        &parent,
        &[
            ("crates/b/Cargo.toml", member),
            ("crates/b/src/lib.rs", "\n"),
        ],
    );
    mentions(&found, "new workspace member `b`");
    let build = format!("{member}build = \"custom.rs\"\n");
    let found = targets(
        &repo,
        &parent,
        &[
            ("crates/b/Cargo.toml", &build),
            ("crates/b/custom.rs", "fn main() {}\n"),
        ],
    );
    mentions(&found, "b:custom-build:build-script-custom");
    let lib = format!("{member}\n[lib]\npath = \"outside/lib.rs\"\n");
    let found = targets(
        &repo,
        &parent,
        &[
            ("crates/b/Cargo.toml", &lib),
            ("crates/b/outside/lib.rs", "\n"),
        ],
    );
    mentions(&found, "not under src/");
}

#[test]
fn fixed_may_not_gain_a_normal_dependency() {
    let repo = TempRepo::new();
    let fixed = "[package]\nname = \"fixed\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    let parent = repo.commit(&[
        ("Cargo.toml", ROOT),
        ("crates/fixed/Cargo.toml", fixed),
        ("crates/fixed/src/lib.rs", "\n"),
        ("crates/a/Cargo.toml", PKG),
        ("crates/a/src/lib.rs", "\n"),
    ]);
    let with = format!("{fixed}\n[dependencies]\na = {{ path = \"../a\" }}\n");
    let found = targets(&repo, &parent, &[("crates/fixed/Cargo.toml", &with)]);
    mentions(&found, "`fixed` has a dependency on `a`");
    let dev = format!("{fixed}\n[dev-dependencies]\na = {{ path = \"../a\" }}\n");
    let found = targets(&repo, &parent, &[("crates/fixed/Cargo.toml", &dev)]);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn dot_components_are_detected_in_target_paths() {
    use std::path::Path;
    use xtask::gate::checks::targets::has_dot_components;
    assert!(has_dot_components(Path::new(
        "/p/crates/a/src/../extra/lib.rs"
    )));
    assert!(has_dot_components(Path::new("/p/crates/a/./src/lib.rs")));
    assert!(!has_dot_components(Path::new("/p/crates/a/src/lib.rs")));
}

#[test]
fn a_target_reached_through_a_symlinked_directory_is_caught() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    std::fs::rename(
        repo.path.join("crates/a/src"),
        repo.path.join("crates/a/real"),
    )
    .unwrap();
    std::os::unix::fs::symlink("real", repo.path.join("crates/a/src")).unwrap();
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-q", "-m", "link"]);
    let candidate = repo.git(&["rev-parse", "HEAD"]);
    let found = target_violations(&repo.path, &parent, &candidate, &[]).unwrap();
    mentions(&found, "goes through a symlink");
}

#[test]
fn turning_off_doctests_requiring_features_or_changing_edition_is_caught() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let doctest = format!("lib.doctest = false\n{PKG}");
    let candidate = repo.commit(&[("crates/a/Cargo.toml", &doctest)]);
    mentions(
        &target_violations(&repo.path, &parent, &candidate, &[]).unwrap(),
        "a:lib:a no longer runs its doctests",
    );
    let features = format!(
        "{PKG}\n[features]\nx = []\n\n[[test]]\nname = \"steer\"\nrequired-features = [\"x\"]\n"
    );
    let found = targets(&repo, &parent, &[("crates/a/Cargo.toml", &features)]);
    mentions(&found, "a:test:steer required-features are not allowed");
    let edition = PKG.replace("2024", "2021");
    let found = targets(&repo, &parent, &[("crates/a/Cargo.toml", &edition)]);
    mentions(&found, "edition changed");
}

#[test]
fn a_symlinked_package_directory_is_caught_structurally_and_by_mode() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    std::fs::rename(repo.path.join("crates/a"), repo.path.join("real_a")).unwrap();
    std::os::unix::fs::symlink("../real_a", repo.path.join("crates/a")).unwrap();
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-q", "-m", "link"]);
    let candidate = repo.git(&["rev-parse", "HEAD"]);
    mentions(
        &target_violations(&repo.path, &parent, &candidate, &[]).unwrap(),
        "goes through a symlink",
    );
}

#[test]
fn required_features_on_any_target_are_rejected() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let required = format!(
        "{PKG}\n[features]\nx = []\n\n[[test]]\nname = \"steer\"\nrequired-features = [\"x\"]\n"
    );
    let found = targets(&repo, &parent, &[("crates/a/Cargo.toml", &required)]);
    mentions(&found, "required-features are not allowed");
}

#[test]
fn a_new_member_is_accepted_only_by_allow_new_member_and_only_at_its_place() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let member = "[package]\nname = \"b\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    let candidate = repo.commit(&[
        ("crates/b/Cargo.toml", member),
        ("crates/b/src/lib.rs", "\n"),
    ]);
    let found = target_violations(&repo.path, &parent, &candidate, &[]).unwrap();
    mentions(&found, "needs --allow-new-member b");
    let named = ["b".to_string()];
    assert!(
        target_violations(&repo.path, &parent, &candidate, &named)
            .unwrap()
            .is_empty()
    );
    let other = ["c".to_string()];
    mentions(
        &target_violations(&repo.path, &parent, &candidate, &other).unwrap(),
        "new workspace member `b`",
    );
    let repo = TempRepo::new();
    let parent = base(&repo);
    let misplaced = repo.commit(&[
        ("crates/x/Cargo.toml", member),
        ("crates/x/src/lib.rs", "\n"),
    ]);
    let found = target_violations(&repo.path, &parent, &misplaced, &named).unwrap();
    mentions(&found, "needs --allow-new-member");
}

const MEMBER: &str = "[package]\nname = \"b\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";

#[test]
fn a_new_proc_macro_is_rejected_even_for_an_allowed_member() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let manifest = format!("lib.proc-macro = true\n{MEMBER}");
    let candidate = repo.commit(&[
        ("crates/b/Cargo.toml", &manifest),
        ("crates/b/src/lib.rs", "\n"),
    ]);
    let found = target_violations(&repo.path, &parent, &candidate, &["b".to_string()]).unwrap();
    mentions(&found, "b:proc-macro:b");
    mentions(&found, "runs code at build time");
}

#[test]
fn an_allowed_new_members_manifest_gets_the_protected_key_rules() {
    for extra in [
        "autotests = false\n",
        "build = \"custom.rs\"\n",
        "autobenches = false\n",
        "\n[[test]]\nname = \"t\"\nharness = false\n",
    ] {
        let repo = TempRepo::new();
        let parent = base(&repo);
        let candidate = repo.commit(&[
            ("crates/b/Cargo.toml", &format!("{MEMBER}{extra}")),
            ("crates/b/src/lib.rs", "\n"),
            ("crates/b/custom.rs", "fn main() {}\n"),
            ("crates/b/tests/t.rs", "\n"),
        ]);
        let found = target_violations(&repo.path, &parent, &candidate, &["b".to_string()]).unwrap();
        mentions(&found, "sets a protected key");
    }
}

#[test]
fn allow_new_member_for_a_crate_that_is_not_new_fails_clearly() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let candidate = repo.commit(&[("crates/a/tests/more.rs", "\n")]);
    for name in ["a", "zzz"] {
        let found =
            target_violations(&repo.path, &parent, &candidate, &[name.to_string()]).unwrap();
        mentions(
            &found,
            &format!("flag `{name}`: that crate is not new in this commit"),
        );
    }
}
