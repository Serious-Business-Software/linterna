use agent::{Engine, NoProgress, parse_command};
use app::game_cmd::{Common, GameCommand};
use app::registry;
use game::replay::load_game_replay;
use game::{Color, DrawItem, DrawList};
use rmcp::ServiceExt;
use rmcp::model::CallToolRequestParams;
use rmcp::transport::TokioChildProcess;
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

#[test]
fn the_agent_opens_the_same_seeded_preview_as_the_cli() {
    let mut agent = Engine::new(registry::agent_registry_with_previews());
    let open = parse_command(
        r#"{"command":"open","game":"survival","seed":42,"sets":["/layout_overlay=true"]}"#,
    )
    .unwrap();
    let result = serde_json::to_value(agent.execute(open, &NoProgress).unwrap()).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_linterna"))
        .args(["game-run", "survival", "--ticks", "0", "--seed", "42"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let cli: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(cli["game"], "survival");
    assert_eq!(cli["tick"], 0);
    assert_eq!(cli["hash"], result["hash"]);

    let session = agent.session(result["session"].as_str().unwrap()).unwrap();
    let mut draw = DrawList::default();
    session.draw(&mut draw);
    assert!(draw.items().iter().any(|(_, _, item)| matches!(
        item,
        DrawItem::Rect {
            color: Color::Red,
            ..
        }
    )));
    assert!(!agent.has_gpu());
}

#[test]
fn survival_replays_verify_through_the_cli_registry() {
    let record = std::env::temp_dir().join(format!("linterna-g1-{}.json", std::process::id()));
    let command = GameCommand::Run {
        common: Common::default(),
        ticks: 2,
        record: Some(record.clone()),
    };
    registry::run_command("survival", command).unwrap();
    let text = std::fs::read_to_string(&record).unwrap();
    std::fs::remove_file(record).unwrap();
    assert_eq!(
        registry::verify_replay(&load_game_replay(&text).unwrap()).unwrap(),
        json!({"ok": true}),
    );
}

#[test]
fn the_repl_enables_the_preview_on_request() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_linterna"))
        .args(["repl", "--previews"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    writeln!(
        input,
        "{}",
        json!({"command": "open", "game": "survival", "seed": 42})
    )
    .unwrap();
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let answer: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(answer["response"], "opened", "{answer}");
}

#[test]
fn mcp_enables_the_preview_on_request() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut command = tokio::process::Command::new(env!("CARGO_BIN_EXE_linterna"));
        command.args(["mcp", "--previews"]);
        let transport = TokioChildProcess::new(command).unwrap();
        let client = ().serve(transport).await.unwrap();
        let result = client
            .peer()
            .call_tool(CallToolRequestParams::new("games"))
            .await
            .unwrap();
        let answer = result.structured_content.unwrap();
        assert!(
            answer["games"]
                .as_array()
                .unwrap()
                .iter()
                .any(|game| game["name"] == "survival")
        );
        client.cancel().await.unwrap();
    });
}
