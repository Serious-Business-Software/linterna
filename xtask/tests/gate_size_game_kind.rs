//! A crate's kind comes from its manifest before the step, so a step cannot make an engine crate count as game code
//! by adding a `linterna` dependency in the same step. A crate the step creates takes its kind from the candidate.

mod support;

use support::{TempRepo, lines};
use xtask::gate::checks::size::{SourceLines, source_lines_by_kind};

const ENGINE: &str = "[package]\nname = \"e\"\n\n[dependencies]\nfixed = { path = \"../fixed\" }\n";
const GAME: &str =
    "[package]\nname = \"e\"\n\n[dependencies]\nlinterna = { path = \"../linterna\" }\n";

#[test]
fn adding_the_facade_in_the_same_step_does_not_make_a_game() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[
        ("crates/e/Cargo.toml", ENGINE),
        ("crates/e/src/lib.rs", "// e\n"),
    ]);
    let body = format!("// e\n{}", lines(400));
    let candidate = repo.commit(&[
        ("crates/e/Cargo.toml", GAME),
        ("crates/e/src/lib.rs", &body),
    ]);
    assert_eq!(
        source_lines_by_kind(&repo.path, &parent, &candidate).unwrap(),
        SourceLines {
            engine: 400,
            game: 0
        }
    );
}

#[test]
fn a_new_game_crate_is_game_code() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("README.md", "r\n")]);
    let body = format!("// n\n{}", lines(399));
    let candidate = repo.commit(&[
        ("crates/n/Cargo.toml", GAME),
        ("crates/n/src/lib.rs", &body),
    ]);
    assert_eq!(
        source_lines_by_kind(&repo.path, &parent, &candidate).unwrap(),
        SourceLines {
            engine: 0,
            game: 400
        }
    );
}
