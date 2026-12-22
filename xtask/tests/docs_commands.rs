//! `cargo xtask docs check`: every command and flag the pages show must exist in the program's help.

use xtask::docs::Page;
use xtask::docs_commands::check_commands;

const LINTERNA: &str = "Usage: linterna <COMMAND>\n\nCommands:\n  game-run  Run\n  mcp  Serve\n  help  Help\n\nOptions:\n  -h, --help  Print help\n";
const GAME_RUN: &str = "Usage: linterna game-run [OPTIONS]\n\nOptions:\n      --ticks <TICKS>\n      --seed <SEED>  [default: 1]\n  -h, --help  Print help\n";
const XTASK: &str = "Usage: xtask <COMMAND>\n\nCommands:\n  new  Make a game\n  help  Help\n";
const NEW: &str = "Usage: xtask new [OPTIONS] <NAME>\n\nOptions:\n      --path <PATH>\n";

fn helps(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

fn page(body: &str) -> Vec<Page> {
    vec![Page {
        rel: "start/x.md".to_string(),
        text: format!("---\ntitle: \"X\"\n---\n\n{body}"),
    }]
}

fn run(body: &str) -> Vec<String> {
    let l = helps(&[("linterna", LINTERNA), ("linterna game-run", GAME_RUN)]);
    let x = helps(&[("cargo xtask", XTASK), ("cargo xtask new", NEW)]);
    check_commands(&page(body), &l, &x)
}

#[test]
fn accepts_real_commands_and_flags() {
    let body = "```sh\ncargo xtask new coin --path ~/g   # comment --bogus\n./target/release/linterna game-run pong --ticks 5 --seed=2\n```\n\nSee `linterna mcp` and `linterna game-run --ticks 3`.\n";
    assert_eq!(run(body), Vec::<String>::new());
}

#[test]
fn rejects_an_unknown_command() {
    let found = run("```sh\nlinterna nope --ticks 1\n```\n");
    assert!(
        found
            .iter()
            .any(|f| f.contains("start/x.md:6") && f.contains("nope")),
        "{found:?}"
    );
}

#[test]
fn rejects_an_unknown_flag() {
    let found = run("Use `linterna game-run --bogus`.\n");
    assert!(found.iter().any(|f| f.contains("--bogus")), "{found:?}");
    let found = run("```sh\ncargo xtask new x --nope\n```\n");
    assert!(found.iter().any(|f| f.contains("--nope")), "{found:?}");
}
