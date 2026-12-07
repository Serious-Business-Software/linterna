//! Game crates (crates that depend on the `linterna` facade) get a 600 line budget and free removals; engine
//! crates keep the 300 line limit, and a mixed step keeps its engine lines within 300 and its total within 600 (WG-9).

mod support;

use support::{TempRepo, lines};
use xtask::gate::checks::size::{SourceLines, check, source_lines_by_kind};
use xtask::{Report, Status, changed_source_lines};

const GAME_MANIFEST: &str =
    "[package]\nname = \"g\"\n\n[dependencies]\nlinterna = { path = \"../linterna\" }\n";
const ENGINE_MANIFEST: &str = "[package]\nname = \"e\"\n\n[dependencies]\nfixed = { path = \"../fixed\" }\n\n[dev-dependencies]\nlinterna = { path = \"../linterna\" }\n";
const FACADE_MANIFEST: &str =
    "[package]\nname = \"linterna\"\n\n[dependencies]\nlinterna-core = { path = \"../core\" }\n";

fn base(repo: &TempRepo) -> String {
    repo.commit(&[
        ("crates/g/Cargo.toml", GAME_MANIFEST),
        ("crates/g/src/lib.rs", "// crates/g/src/lib.rs\n"),
        ("crates/e/Cargo.toml", ENGINE_MANIFEST),
        ("crates/e/src/lib.rs", "// crates/e/src/lib.rs\n"),
        ("crates/linterna/Cargo.toml", FACADE_MANIFEST),
        (
            "crates/linterna/src/lib.rs",
            "// crates/linterna/src/lib.rs\n",
        ),
    ])
}

fn passes(repo: &TempRepo, parent: &str, candidate: &str) -> bool {
    let mut report = Report::default();
    check(&mut report, &repo.path, parent, candidate);
    let row = report.rows.iter().find(|r| r.0 == "size").unwrap();
    matches!(row.1, Status::Pass)
}

fn grow(path: &str, n: usize) -> (String, String) {
    (path.to_string(), format!("// {path}\n{}", lines(n)))
}

fn step(repo: &TempRepo, files: &[(String, String)]) -> String {
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(p, t)| (p.as_str(), t.as_str()))
        .collect();
    repo.commit(&files)
}

#[test]
fn a_game_crate_may_change_up_to_600_lines() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let candidate = step(&repo, &[grow("crates/g/src/lib.rs", 600)]);
    assert_eq!(
        source_lines_by_kind(&repo.path, &parent, &candidate).unwrap(),
        SourceLines {
            engine: 0,
            game: 600
        }
    );
    assert!(passes(&repo, &parent, &candidate));
    let more = step(&repo, &[grow("crates/g/src/lib.rs", 1201)]);
    assert!(!passes(&repo, &candidate, &more));
}

#[test]
fn engine_crates_and_the_facade_keep_300() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let engine = step(&repo, &[grow("crates/e/src/lib.rs", 301)]);
    assert!(!passes(&repo, &parent, &engine));
    let facade = step(&repo, &[grow("crates/linterna/src/lib.rs", 301)]);
    assert_eq!(
        source_lines_by_kind(&repo.path, &engine, &facade).unwrap(),
        SourceLines {
            engine: 301,
            game: 0
        }
    );
    assert!(!passes(&repo, &engine, &facade));
    let tool = step(&repo, &[grow("xtask/src/tool.rs", 301)]);
    assert!(!passes(&repo, &facade, &tool));
}

#[test]
fn a_mixed_step_keeps_engine_lines_within_300_and_the_total_within_600() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let ok = step(
        &repo,
        &[
            grow("crates/e/src/lib.rs", 300),
            grow("crates/g/src/lib.rs", 300),
        ],
    );
    assert!(passes(&repo, &parent, &ok));
    let too_much_engine = step(
        &repo,
        &[
            grow("crates/e/src/lib.rs", 301),
            grow("crates/g/src/lib.rs", 0),
        ],
    );
    assert!(!passes(&repo, &parent, &too_much_engine));
    let too_much_in_all = step(
        &repo,
        &[
            grow("crates/e/src/lib.rs", 200),
            grow("crates/g/src/lib.rs", 401),
        ],
    );
    assert!(!passes(&repo, &parent, &too_much_in_all));
}

#[test]
fn removed_game_lines_are_free_but_still_count_in_the_plain_total() {
    let repo = TempRepo::new();
    base(&repo);
    let parent = step(&repo, &[grow("crates/g/src/lib.rs", 500)]);
    let replaced = step(
        &repo,
        &[(
            "crates/g/src/lib.rs".to_string(),
            (0..500).map(|i| format!("// new {i}\n")).collect(),
        )],
    );
    assert_eq!(
        source_lines_by_kind(&repo.path, &parent, &replaced).unwrap(),
        SourceLines {
            engine: 0,
            game: 500
        }
    );
    assert!(passes(&repo, &parent, &replaced));
    assert_eq!(
        changed_source_lines(&repo.path, &parent, &replaced).unwrap(),
        1001
    );
}

#[test]
fn a_new_game_crate_counts_as_a_game() {
    let repo = TempRepo::new();
    let parent = base(&repo);
    let candidate = step(
        &repo,
        &[
            (
                "crates/h/Cargo.toml".to_string(),
                GAME_MANIFEST.replace("\"g\"", "\"h\""),
            ),
            grow("crates/h/src/lib.rs", 450),
        ],
    );
    assert_eq!(
        source_lines_by_kind(&repo.path, &parent, &candidate).unwrap(),
        SourceLines {
            engine: 0,
            game: 451
        }
    );
    assert!(passes(&repo, &parent, &candidate));
}
