mod support;
use support::{TempRepo, lines};
use xtask::changed_source_lines;
use xtask::gate::checks::static_checks::{
    cfg_test_files, float_failures, forbidden_constructs, redact_held_out, source_files,
};

// Spelled in pieces so this file does not itself contain the attribute text the protected check looks for.
const CFG_TEST: &str = concat!("#[cf", "g(test)]");
const CFG_ATTR: &str = concat!("#[cfg", "_attr(all(), path = \"x.rs\")]");

fn base(repo: &TempRepo) -> String {
    repo.commit(&[
        ("crates/x/src/lib.rs", "// base\n"),
        ("crates/x/tests/t.rs", "// t\n"),
    ])
}

#[test]
fn size_counts_every_non_test_rust_and_wgsl_file_in_any_case() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let candidate = repo.commit(&[
        ("crates/x/extra/big.rs", &lines(400)),
        ("crates/x/Src/Other.RS", &lines(10)),
        ("shaders/a.WGSL", &lines(5)),
        ("crates/x/tests/more.rs", &lines(500)),
        ("xtask/tests/more.rs", &lines(500)),
        ("docs/notes.md", &lines(500)),
    ]);
    assert_eq!(
        changed_source_lines(&repo.path, &parent, &candidate).unwrap(),
        415
    );
}

#[test]
fn a_binary_file_does_not_break_the_size_count() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    std::fs::write(repo.path.join("logo.png"), [0u8, 159, 146, 150]).unwrap();
    let candidate = repo.commit(&[("crates/x/src/lib.rs", "// base\n// more\n")]);
    assert_eq!(
        changed_source_lines(&repo.path, &parent, &candidate).unwrap(),
        1
    );
}

#[test]
fn the_static_scan_reaches_files_outside_src_but_not_tests() {
    let repo = TempRepo::new();
    repo.commit(&[
        ("crates/sim/src/lib.rs", "\n"),
        ("crates/sim/extra/f.rs", "pub fn f() -> f64 { 1.0 }\n"),
        (
            "crates/sim/extra/c.rs",
            &format!("{CFG_TEST}\nmod t {{}}\n"),
        ),
        (
            "crates/sim/tests/t.rs",
            &format!("fn g() -> f64 {{ 1.5 }}\n{CFG_TEST}\n"),
        ),
        ("crates/x/shader.wgsl", "// w\n"),
    ]);
    let rel: Vec<String> = source_files(&repo.path)
        .iter()
        .map(|p| {
            p.strip_prefix(&repo.path)
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert!(
        rel.contains(&"crates/sim/extra/f.rs".to_string()),
        "{rel:?}"
    );
    assert!(rel.contains(&"crates/x/shader.wgsl".to_string()), "{rel:?}");
    assert!(!rel.iter().any(|p| p.contains("/tests/")), "{rel:?}");
    let floats = float_failures(&repo.path);
    assert!(
        floats.iter().any(|f| f.contains("crates/sim/extra/f.rs")),
        "{floats:?}"
    );
    let cfg = cfg_test_files(&repo.path);
    assert!(cfg.iter().any(|f| f.ends_with("extra/c.rs")), "{cfg:?}");
}

#[test]
fn path_attributes_and_include_are_forbidden_in_source() {
    for bad in [
        "#[path = \"../extra/big.rs\"]\nmod extra;\n",
        "#[ path=\"x.rs\" ] mod m;\n",
        "include!(\"../extra/big.rs\");\n",
        "include! [ \"x.rs\" ];\n",
        &*format!("{CFG_ATTR}\nmod m;\n"),
    ] {
        assert!(!forbidden_constructs(bad).is_empty(), "{bad:?}");
    }
    for fine in [
        "// #[path = \"x.rs\"]\n",
        "let s = \"include!(x)\";\n",
        "let path = \"a\";\nlet p = std::path::Path::new(path);\n",
        "const A: &str = include_str!(\"a.txt\");\n",
        "#[derive(Debug)]\nstruct S;\n",
    ] {
        assert!(forbidden_constructs(fine).is_empty(), "{fine:?}");
    }
}

#[test]
fn held_out_hits_are_reported_once_without_a_location() {
    let found = vec![
        "crates/a/src/lib.rs:2: source matches a held-out scenario identity".to_string(),
        "crates/b/src/lib.rs:1: source matches a held-out scenario identity".to_string(),
        "crates/c/src/lib.rs:9: contains scenario name \"tuning\"".to_string(),
    ];
    let out = redact_held_out(found);
    assert_eq!(
        out,
        vec![
            "crates/c/src/lib.rs:9: contains scenario name \"tuning\"".to_string(),
            "source matches a held-out scenario identity".to_string()
        ]
    );
}
