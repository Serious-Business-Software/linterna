//! BR-11: the facade check reads the dependency forms cargo accepts: a `[dev-dependencies.linterna]` table, a
//! quoted key, a `[package]` line with a comment, and the `linterna` package itself; a `linterna` key outside the
//! dependency tables does not count.

use agent::{Engine, NoProgress, Registry, Response, entry, parse_command};
use game::Inputs;
use game::repro::BugBundle;
use game::session::Session;
use pong::Pong;
use std::path::PathBuf;

fn warned(name: &str, manifest: &str) -> bool {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("g")).unwrap();
    let root = root.canonicalize().unwrap();
    std::fs::write(root.join("g/Cargo.toml"), manifest).unwrap();
    let config = serde_json::from_str(include_str!("../../pong/pong.json")).unwrap();
    let mut s = Session::<Pong>::from_json(config, 2, 60).unwrap();
    s.step(&Inputs::default());
    std::fs::write(
        root.join("r.json"),
        BugBundle::of(&s, None).unwrap().to_json(),
    )
    .unwrap();
    let registry = Registry {
        entries: vec![entry::<Pong>(include_str!("../../pong/pong.json"), "Pong")],
    };
    let mut e = Engine::with_root(registry, &root).unwrap();
    let cmd = r#"{"command": "repro", "path": "r.json", "tests": "g/tests"}"#;
    match e.execute(parse_command(cmd).unwrap(), &NoProgress).unwrap() {
        Response::Reproduced { message, .. } => message.contains("warning"),
        other => panic!("expected Reproduced, got {other:?}"),
    }
}

#[test]
fn dependency_tables_quoted_keys_and_comments_count() {
    let table = "[package] # the game\nname = \"g\"\n\n[dev-dependencies.linterna]\npath = \"../linterna\"\n";
    assert!(!warned("agent_repro_manifest_table", table));
    let quoted = "[package]\nname = \"g\"\n[dependencies]\n\"linterna\" = { path = \"..\" }\n";
    assert!(!warned("agent_repro_manifest_quoted", quoted));
    let itself = "[package]\nname = \"linterna\"\nversion = \"1.0.0\"\n";
    assert!(!warned("agent_repro_manifest_itself", itself));
}

#[test]
fn a_linterna_key_outside_the_dependency_tables_does_not_count() {
    let feature = "[package]\nname = \"g\"\n[features]\nlinterna = []\n";
    assert!(warned("agent_repro_manifest_feature", feature));
}
