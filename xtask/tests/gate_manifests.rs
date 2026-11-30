mod support;
use support::TempRepo;
use xtask::protected_violations;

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

fn mentions(found: &[String], word: &str) {
    assert!(
        found.iter().any(|v| v.contains(word)),
        "expected {word:?} in {found:?}"
    );
}

#[test]
fn obscure_keys_in_a_new_manifest_are_flagged_but_plain_ones_are_not() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let plain = repo.commit(&[(
        "crates/b/Cargo.toml",
        "[package]\nname = \"b\"\n\n[[test]]\nname = \"t\"\n",
    )]);
    assert!(
        protected_violations(&repo.path, &parent, &plain)
            .unwrap()
            .is_empty()
    );
    let quoted = repo.commit(&[(
        "crates/c/Cargo.toml",
        "[package]\nname = \"c\"\n\n[\"lib\"]\npath = \"x.rs\"\n",
    )]);
    mentions(
        &protected_violations(&repo.path, &plain, &quoted).unwrap(),
        "forbidden line",
    );
}

#[test]
fn paths_that_collide_case_insensitively_are_rejected() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let id = repo.git(&["hash-object", "-w", "crates/a/Cargo.toml"]);
    let entry = format!("100644,{id},crates/a/cargo.toml");
    repo.git(&["update-index", "--add", "--cacheinfo", &entry]);
    repo.git(&["commit", "-q", "-m", "collide"]);
    let candidate = repo.git(&["rev-parse", "HEAD"]);
    mentions(
        &protected_violations(&repo.path, &parent, &candidate).unwrap(),
        "case-insensitively",
    );
}

#[test]
fn toml_strings_are_read_with_escapes_and_literals() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let benign = [
        "description = \"say \\\"hi\\\" and test = 1\"\n",
        "description = 'a literal with test = 1 inside'\n",
        "edition-note = \"caf\\u00e9\"\n",
    ];
    for line in benign {
        let candidate = repo.commit(&[("crates/a/Cargo.toml", &format!("{PKG}{line}"))]);
        let v = protected_violations(&repo.path, &parent, &candidate).unwrap();
        assert!(v.is_empty(), "{line:?}: {v:?}");
    }
    let hostile = [
        "'autotests' = false\n",
        "description = \"unterminated\n",
        "\"auto\\u0074ests\" = false\n",
        "x = { 'test' = 1 }\n",
    ];
    for line in hostile {
        let candidate = repo.commit(&[("crates/a/Cargo.toml", &format!("{PKG}{line}"))]);
        let v = protected_violations(&repo.path, &parent, &candidate).unwrap();
        assert!(!v.is_empty(), "{line:?} must fail closed");
    }
}

#[test]
fn non_ascii_and_file_versus_directory_collisions_fail_closed() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let candidate = repo.commit(&[("crates/a/tests/caf\u{e9}.rs", "\n")]);
    mentions(
        &protected_violations(&repo.path, &parent, &candidate).unwrap(),
        "non-ASCII",
    );
    let repo = TempRepo::new();
    let parent = base(&repo);
    let id = repo.git(&["hash-object", "-w", "crates/a/Cargo.toml"]);
    // `crates/a/Src` as a file collides with the directory `crates/a/src`.
    repo.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        &format!("100644,{id},crates/a/Src"),
    ]);
    repo.git(&["commit", "-q", "-m", "collide"]);
    let candidate = repo.git(&["rev-parse", "HEAD"]);
    mentions(
        &protected_violations(&repo.path, &parent, &candidate).unwrap(),
        "case-insensitively",
    );
}

#[test]
fn escaped_redirected_and_doctest_manifest_edits_are_forbidden_lines() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let redirect = format!("{PKG}\n[[\"test\"]]\nname = \"steer\"\npath = \"extra/empty.rs\"\n");
    let escaped = format!("{PKG}\"auto\\u0074ests\" = false\n");
    let doctest = format!("lib.doctest = false\n{PKG}");
    for manifest in [redirect, escaped, doctest] {
        let candidate = repo.commit(&[("crates/a/Cargo.toml", &manifest)]);
        mentions(
            &protected_violations(&repo.path, &parent, &candidate).unwrap(),
            "forbidden line",
        );
    }
}

#[test]
fn a_symlinked_package_directory_is_rejected_by_mode() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    std::fs::rename(repo.path.join("crates/a"), repo.path.join("real_a")).unwrap();
    std::os::unix::fs::symlink("../real_a", repo.path.join("crates/a")).unwrap();
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-q", "-m", "link"]);
    let candidate = repo.git(&["rev-parse", "HEAD"]);
    mentions(
        &protected_violations(&repo.path, &parent, &candidate).unwrap(),
        "symlink in the candidate tree",
    );
}

#[test]
fn feature_table_key_lines_and_default_are_protected() {
    let repo = TempRepo::new();
    let features = format!("{PKG}\n[features]\ndefault = [\"x\"]\nx = []\n");
    let parent = repo.commit(&[
        ("Cargo.toml", ROOT),
        ("crates/a/Cargo.toml", &features),
        ("crates/a/src/lib.rs", "\n"),
    ]);
    for edited in [
        features.replace("default = [\"x\"]\n", ""),
        features.replace("x = []", "x = []\ny = []"),
        features.replace("default = [\"x\"]", "default = []"),
    ] {
        let candidate = repo.commit(&[("crates/a/Cargo.toml", &edited)]);
        let v = protected_violations(&repo.path, &parent, &candidate).unwrap();
        assert!(!v.is_empty(), "{edited}");
    }
}

#[test]
fn continuation_lines_of_features_enabled_by_default_are_protected() {
    let repo = TempRepo::new();
    let features = format!(
        "{PKG}\n[features]\ndefault = [\"a\"]\na = [\"b\"]\nb = [\n    \"c\",\n]\nunrelated = [\n    \"d\",\n]\n"
    );
    let parent = repo.commit(&[
        ("Cargo.toml", ROOT),
        ("crates/a/Cargo.toml", &features),
        ("crates/a/src/lib.rs", "\n"),
    ]);
    let drop_c = repo.commit(&[("crates/a/Cargo.toml", &features.replace("    \"c\",\n", ""))]);
    assert!(
        !protected_violations(&repo.path, &parent, &drop_c)
            .unwrap()
            .is_empty()
    );
    let more = features.replace("    \"d\",\n", "    \"d\",\n    \"e\",\n");
    let add_e = repo.commit(&[("crates/a/Cargo.toml", &more)]);
    assert!(
        protected_violations(&repo.path, &parent, &add_e)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn single_quoted_target_headers_are_fine_but_other_quoted_headers_are_not() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let ok = format!("{PKG}\n[target.'cfg(unix)'.dependencies]\n");
    let candidate = repo.commit(&[("crates/a/Cargo.toml", &ok)]);
    assert!(
        protected_violations(&repo.path, &parent, &candidate)
            .unwrap()
            .is_empty()
    );
    for bad in [
        "['lib']\npath = \"x.rs\"\n",
        "[[ 'test' ]]\nname = \"t\"\n",
        "[target.\"x\".dependencies]\n",
    ] {
        let candidate = repo.commit(&[("crates/a/Cargo.toml", &format!("{PKG}\n{bad}"))]);
        assert!(
            !protected_violations(&repo.path, &parent, &candidate)
                .unwrap()
                .is_empty(),
            "{bad}"
        );
    }
}

#[test]
fn triple_quoted_strings_fail_closed() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    // The last two balance on one line, which the per-line quote tracker used to accept.
    for opener in [
        "description = \"\"\"x\"\"\"\n",
        "description = '''x'''\n",
        "description = '''\nautotests = false\n'''\n",
        "description = \"\"\"\nautotests = false\n\"\"\"\n",
    ] {
        let candidate = repo.commit(&[("crates/a/Cargo.toml", &format!("{PKG}{opener}"))]);
        let v = protected_violations(&repo.path, &parent, &candidate).unwrap();
        assert!(!v.is_empty(), "{opener:?}");
    }
}
