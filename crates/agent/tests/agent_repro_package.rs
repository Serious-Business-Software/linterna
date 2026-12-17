//! BR-10: `repro` warns, in its message, when the tests folder is not the `tests/` of a package that depends on
//! the `linterna` facade, since the generated test calls `linterna::repro` and cargo would not build it there.

use agent::{Engine, NoProgress, Registry, Response, entry, parse_command};
use game::Inputs;
use game::repro::BugBundle;
use game::session::Session;
use pong::Pong;
use std::path::{Path, PathBuf};

fn setup(name: &str) -> (PathBuf, Engine) {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let config = serde_json::from_str(include_str!("../../pong/pong.json")).unwrap();
    let mut s = Session::<Pong>::from_json(config, 2, 60).unwrap();
    for _ in 0..10 {
        s.step(&Inputs::default());
    }
    std::fs::write(
        root.join("r.json"),
        BugBundle::of(&s, None).unwrap().to_json(),
    )
    .unwrap();
    let registry = Registry {
        entries: vec![entry::<Pong>(include_str!("../../pong/pong.json"), "Pong")],
    };
    let engine = Engine::with_root(registry, &root).unwrap();
    (root, engine)
}

fn message(e: &mut Engine, tests: &str) -> String {
    let cmd = serde_json::json!({"command": "repro", "path": "r.json", "tests": tests}).to_string();
    match e
        .execute(parse_command(&cmd).unwrap(), &NoProgress)
        .unwrap()
    {
        Response::Reproduced { message, test, .. } => {
            assert!(test.is_some(), "the test is still written: {message}");
            message
        }
        other => panic!("expected Reproduced, got {other:?}"),
    }
}

fn package(root: &Path, dir: &str, manifest: &str) {
    std::fs::create_dir_all(root.join(dir)).unwrap();
    std::fs::write(root.join(dir).join("Cargo.toml"), manifest).unwrap();
}

#[test]
fn a_package_on_the_facade_gets_no_warning() {
    let (root, mut e) = setup("agent_repro_package_ok");
    let manifest =
        "[package]\nname = \"g\"\n\n[dev-dependencies]\nlinterna = { path = \"../linterna\" }\n";
    package(&root, "crates/g", manifest);
    let said = message(&mut e, "crates/g/tests");
    assert!(!said.contains("warning"), "{said}");
}

#[test]
fn a_package_without_the_facade_is_warned_about() {
    let (root, mut e) = setup("agent_repro_package_no_facade");
    package(
        &root,
        "crates/p",
        "[package]\nname = \"p\"\n\n[dependencies]\ngame = { path = \"../game\" }\n",
    );
    let said = message(&mut e, "crates/p/tests");
    assert!(
        said.contains(
            "warning: the package of the tests folder does not depend on the linterna facade"
        ),
        "{said}"
    );
}

#[test]
fn a_folder_outside_any_package_is_warned_about() {
    let (root, mut e) = setup("agent_repro_package_none");
    package(&root, ".", "[workspace]\nmembers = []\n");
    let said = message(&mut e, "tests");
    assert!(
        said.contains("warning: the tests folder is not the tests/ folder of a package"),
        "{said}"
    );
}
