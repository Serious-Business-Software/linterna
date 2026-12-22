//! `cargo xtask docs reference`: the command line and MCP tool pages are generated from the real program.

use serde_json::json;
use xtask::docs_reference::{drift, parse_commands, render_cli, render_mcp};

const ROOT_HELP: &str = "Linterna, a game engine\n\nUsage: linterna <COMMAND>\n\nCommands:\n  run   Open a window\n  game-run  Run a game headlessly\n  help  Print this message\n\nOptions:\n  -h, --help  Print help\n";

#[test]
fn parses_subcommands_from_help() {
    assert_eq!(parse_commands(ROOT_HELP), vec!["run", "game-run"]);
}

#[test]
fn cli_page_has_front_matter_and_each_help() {
    let helps = vec![
        ("linterna".to_string(), ROOT_HELP.to_string()),
        (
            "linterna run".to_string(),
            "Open a window\n\nUsage: linterna run\n".to_string(),
        ),
    ];
    let page = render_cli("0.7.0", &helps);
    assert!(
        page.starts_with("---\ntitle: \"Command line reference\"\n"),
        "{page}"
    );
    assert!(page.contains("engine_version: \"0.7.0\""), "{page}");
    assert!(page.contains("## linterna run\n"), "{page}");
    assert!(page.contains("Usage: linterna run"), "{page}");
}

#[test]
fn mcp_page_lists_tools_and_parameters() {
    let tools = json!([
        {"name": "open", "description": "Start a session.\nSecond line.", "inputSchema": {
            "type": "object", "required": ["game"],
            "properties": {
                "game": {"type": "string", "description": "The game."},
                "seed": {"type": ["integer", "null"], "description": "The seed | optional."}
            }}},
        {"name": "games", "description": "List the games.", "inputSchema": {"type": "object", "properties": {}}}
    ]);
    let page = render_mcp("0.7.0", "Be brief.", &tools);
    assert!(page.contains("## open\n"), "{page}");
    assert!(page.contains("Start a session. Second line."), "{page}");
    assert!(
        page.contains("| `game` | string | yes | The game. |"),
        "{page}"
    );
    assert!(
        page.contains("| `seed` | integer or null | no | The seed \\| optional. |"),
        "{page}"
    );
    assert!(page.contains("## games\n"), "{page}");
    assert!(page.contains("Be brief."), "{page}");
}

#[test]
fn drift_names_a_page_that_differs_or_is_missing() {
    let dir = xtask::docs::unique_temp("docs-drift");
    std::fs::create_dir_all(dir.join("agent")).unwrap();
    std::fs::write(dir.join("agent/a.md"), "same").unwrap();
    std::fs::write(dir.join("agent/b.md"), "old").unwrap();
    let gen_ = |n: &str, t: &str| (format!("agent/{n}.md"), t.to_string());
    let found = drift(&dir, &[gen_("a", "same"), gen_("b", "new"), gen_("c", "x")]);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        found[0].starts_with("agent/b.md") && found[1].starts_with("agent/c.md"),
        "{found:?}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
