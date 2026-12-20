//! GG-2: tests in one binary run in parallel in one process, so a temp path built only from `std::process::id()` is
//! one path for all of them, and several tests writing it race and fail at random. red_green refuses such a path in
//! an added or changed test file with more than one test, before it builds anything.
mod support;
use support::TempRepo;
use xtask::gate::checks::red_green::{RedFlags, check_flags};
use xtask::gate::checks::temp_paths::shared_temp_paths;
use xtask::{Report, Status};

const HELPER: &str = r#"
fn run_file() -> std::path::PathBuf {
    std::env::temp_dir()
        .join(format!("lin-run-{}", std::process::id()))
        .join("run.json")
}

#[test]
fn writes() { std::fs::write(run_file(), "a").unwrap(); }

#[test]
fn reads() { std::fs::write(run_file(), "b").unwrap(); }
"#;

#[test]
fn a_pid_only_path_in_a_helper_two_tests_share_is_flagged() {
    assert_eq!(shared_temp_paths(HELPER), vec!["lin-run-{}"]);
}

#[test]
fn the_same_pid_only_path_in_two_tests_is_flagged_even_split_over_lines() {
    let text = "#[test]\nfn a() {\n    let p = format!(\n        \"lin-{}\",\n        std::process::id()\n    );\n}\n\
                #[test]\n#[should_panic(expected = \"x\")]\nfn b() { let p = format!(\"lin-{}\", process::id()); }\n";
    assert_eq!(shared_temp_paths(text), vec!["lin-{}"]);
}

#[test]
fn a_path_of_its_own_per_test_or_with_a_counter_passes() {
    let own = "#[test]\nfn a() { format!(\"lin-{}-a\", std::process::id()); }\n\
               #[test]\nfn b() { format!(\"lin-{}-b\", std::process::id()); }\n";
    assert!(shared_temp_paths(own).is_empty());
    let counted = HELPER.replace("\"lin-run-{}\"", "\"lin-run-{}-{n}\"");
    assert!(shared_temp_paths(&counted).is_empty());
    let named = HELPER.replace(
        "format!(\"lin-run-{}\", std::process::id())",
        "format!(\"lin-run-{}-{}\", std::process::id(), name)",
    );
    assert!(shared_temp_paths(&named).is_empty());
}

#[test]
fn one_test_alone_and_comments_pass() {
    let single = HELPER.replacen("#[test]", "", 1);
    assert!(shared_temp_paths(&single).is_empty());
    let commented =
        "// format!(\"x-{}\", std::process::id())\n#[test]\nfn a() {}\n#[test]\nfn b() {}\n";
    assert!(shared_temp_paths(commented).is_empty());
}

#[test]
fn a_helper_that_takes_a_name_and_tests_joining_their_own_files_pass() {
    let named = HELPER
        .replace("fn run_file()", "fn run_file(name: &str)")
        .replace(".join(\"run.json\")", ".join(name)");
    assert!(shared_temp_paths(&named).is_empty());
    let joined = "#[test]\nfn a() { dir.join(format!(\"lin-{}\", process::id())).join(\"a\"); }\n\
                  #[test]\nfn b() { dir.join(format!(\"lin-{}\", process::id())).join(\"b\"); }\n";
    assert!(shared_temp_paths(joined).is_empty());
}

#[test]
fn a_shared_path_inside_a_string_literal_is_only_text() {
    let quoted =
        format!("const T: &str = r#\"{HELPER}\"#;\n#[test]\nfn a() {{}}\n#[test]\nfn b() {{}}\n");
    assert!(shared_temp_paths(&quoted).is_empty());
    let escaped = format!(
        "const T: &str = {HELPER:?};\n#[test]\nfn a() {{ let c = '\"'; }}\n#[test]\nfn b() {{}}\n"
    );
    assert!(shared_temp_paths(&escaped).is_empty());
}

const ROOT: &str = "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"3\"\n";
const MANIFEST: &str = "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";

#[test]
fn red_green_refuses_a_new_test_file_with_a_shared_temp_path() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[
        (".gitignore", "target\nCargo.lock\n"),
        ("Cargo.toml", ROOT),
        ("crates/a/Cargo.toml", MANIFEST),
        ("crates/a/src/lib.rs", "pub fn f() -> i32 { 1 }\n"),
    ]);
    let candidate = repo.commit(&[
        ("crates/a/src/lib.rs", "pub fn f() -> i32 { 2 }\n"),
        ("crates/a/tests/runs.rs", HELPER),
    ]);
    let mut report = Report::default();
    check_flags(
        &mut report,
        &repo.path,
        &parent,
        &candidate,
        &RedFlags::default(),
        None,
    );
    let (_, status, detail) = &report.rows[0];
    assert_eq!(*status, Status::Fail, "{detail}");
    assert!(
        detail.starts_with(
            "crates/a/tests/runs.rs: more than one test shares the temp path \"lin-run-{}\""
        ),
        "{detail}"
    );
    assert!(detail.contains("a per-call counter"), "{detail}");
}
