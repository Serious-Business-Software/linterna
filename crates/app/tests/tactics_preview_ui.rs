//! Verifies `samples::tactics::Tactics` is registered as a `--previews` game with real UI widgets across
//! the agent engine, `linterna game-capture`, `linterna repl`, and `linterna mcp --previews`.

use agent::{Engine, NoProgress, parse_command};
use app::Catalog;
use app::game_cmd::{Common, GameCommand};
use app::registry::{agent_registry, agent_registry_with_previews, default_config};
use game::WidgetId;
use rmcp::model::CallToolRequestParams;
use rmcp::transport::TokioChildProcess;
use rmcp::{RoleClient, ServiceExt};
use samples::tactics::{ADVANCE, END_TURN, TacticsConfig, pick};
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

static NEXT_DIR: AtomicU32 = AtomicU32::new(0);

struct ScratchDir(PathBuf);

impl ScratchDir {
    fn new(label: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock after epoch")
            .as_nanos();
        let seq = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "linterna-tactics-preview-{label}-{}-{nanos}-{seq}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create scratch dir");
        Self(dir.canonicalize().expect("canonicalize scratch dir"))
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run_cmd(engine: &mut Engine, line: &str) -> Value {
    let cmd = parse_command(line).unwrap_or_else(|e| panic!("{line}: {e}"));
    let response = engine
        .execute(cmd, &NoProgress)
        .unwrap_or_else(|e| panic!("{line}: {e}"));
    serde_json::to_value(response).expect("JSON response")
}

fn hex_id(id: WidgetId) -> String {
    format!("#{:08x}", id.0)
}

fn run_repl(root: &Path, previews: bool, commands: &[&str]) -> Vec<Value> {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_linterna"));
    cmd.arg("repl");
    if previews {
        cmd.arg("--previews");
    }
    cmd.arg("--root")
        .arg(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("spawn linterna repl");
    let mut stdin = child.stdin.take().expect("repl stdin");
    for line in commands {
        writeln!(stdin, "{line}").expect("write repl command");
    }
    drop(stdin);
    let output = child.wait_with_output().expect("wait for linterna repl");
    assert!(
        output.status.success(),
        "linterna repl exited non-zero: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).expect("repl stdout UTF-8");
    stdout
        .lines()
        .map(|line| {
            serde_json::from_str(line)
                .unwrap_or_else(|e| panic!("invalid JSON from repl ({e}): {line:?}"))
        })
        .collect()
}

#[test]
fn tactics_is_preview_only_and_exposes_ui_in_agent_engine() {
    let default_names: Vec<&str> = agent_registry().entries.iter().map(|e| e.name).collect();
    assert!(
        !default_names.contains(&"tactics"),
        "tactics must stay out of the default catalog: {default_names:?}"
    );

    let preview_registry = agent_registry_with_previews();
    let preview_names: Vec<&str> = preview_registry.entries.iter().map(|e| e.name).collect();
    assert!(
        preview_names.contains(&"tactics"),
        "tactics must be in the previews catalog: {preview_names:?}"
    );

    let embedded_config: Value =
        serde_json::from_str(default_config("tactics").expect("tactics default config"))
            .expect("tactics.json must parse");
    let struct_default =
        serde_json::to_value(TacticsConfig::default()).expect("TacticsConfig::default()");
    assert_eq!(
        embedded_config, struct_default,
        "embedded tactics.json must match TacticsConfig::default()"
    );

    let root = ScratchDir::new("engine");
    let mut engine = Engine::with_root(preview_registry, &root.0).expect("engine");

    let opened = run_cmd(
        &mut engine,
        r#"{"command": "open", "game": "tactics", "seed": 1}"#,
    );
    let session = opened["session"].as_str().expect("session id").to_string();
    let initial_hash = opened["hash"].as_str().expect("initial hash").to_string();

    let ui_before = run_cmd(
        &mut engine,
        &format!(r#"{{"command": "ui", "session": "{session}"}}"#),
    );
    let widgets_before = ui_before["widgets"].as_str().expect("widgets string");
    assert!(
        !widgets_before.is_empty(),
        "tactics must declare widgets at tick 0"
    );
    assert_eq!(ui_before["warnings"], json!([]));
    assert!(
        widgets_before.contains(&hex_id(END_TURN)) && widgets_before.contains("\"End turn\""),
        "missing units.end button: {widgets_before}"
    );
    assert!(
        widgets_before.contains(&hex_id(pick(0)))
            && widgets_before.contains(&hex_id(pick(1)))
            && widgets_before.contains("\"Ada\"")
            && widgets_before.contains("\"Bo\""),
        "missing units.pick buttons: {widgets_before}"
    );

    let bo_before = run_cmd(
        &mut engine,
        &format!(r#"{{"command": "state", "session": "{session}", "pointer": "/units/1"}}"#),
    );
    let bo_tile_before = bo_before["value"]["tile"].clone();
    assert_eq!(bo_before["value"]["done"], false);

    let pick_step = run_cmd(
        &mut engine,
        &format!(
            r#"{{"command": "step", "session": "{session}", "ticks": 1, "inputs": {{"players": [{{}}], "ui": {{"activate": "units.pick#1"}}}}}}"#
        ),
    );
    assert!(
        pick_step.get("ui_rejected").is_none() || pick_step["ui_rejected"] == json!([]),
        "activate units.pick#1 was rejected: {pick_step}"
    );
    let picked_hash = pick_step["hash"].as_str().expect("picked hash").to_string();
    assert_ne!(
        picked_hash, initial_hash,
        "selecting a unit must change state hash"
    );

    let ui_selected = run_cmd(
        &mut engine,
        &format!(r#"{{"command": "ui", "session": "{session}"}}"#),
    );
    let widgets_selected = ui_selected["widgets"].as_str().expect("widgets string");
    assert!(
        widgets_selected.contains(&hex_id(ADVANCE)) && widgets_selected.contains("\"Advance\""),
        "selecting Bo must show actions.advance button: {widgets_selected}"
    );

    let nav_step = run_cmd(
        &mut engine,
        &format!(
            r#"{{"command": "step", "session": "{session}", "ticks": 1, "inputs": {{"players": [{{}}], "ui": {{"navigate": "right"}}}}}}"#
        ),
    );
    assert!(
        nav_step.get("ui_rejected").is_none() || nav_step["ui_rejected"] == json!([]),
        "navigate right was rejected: {nav_step}"
    );
    let nav_hash = nav_step["hash"].as_str().expect("nav hash").to_string();
    assert_ne!(
        nav_hash, picked_hash,
        "navigate right must move focus and change state hash"
    );

    let ui_after_nav = run_cmd(
        &mut engine,
        &format!(r#"{{"command": "ui", "session": "{session}"}}"#),
    );
    let widgets_after_nav = ui_after_nav["widgets"].as_str().expect("widgets string");
    let cy_id = hex_id(pick(2));
    assert!(
        widgets_after_nav.lines().any(|line| {
            line.contains(&cy_id) && line.contains("\"Cy\"") && line.contains("focused")
        }),
        "navigate right from Bo should focus Cy ({cy_id}): {widgets_after_nav}"
    );

    let advance_step = run_cmd(
        &mut engine,
        &format!(
            r#"{{"command": "step", "session": "{session}", "ticks": 1, "inputs": {{"players": [{{}}], "ui": {{"activate": "actions.advance"}}}}}}"#
        ),
    );
    assert!(
        advance_step.get("ui_rejected").is_none() || advance_step["ui_rejected"] == json!([]),
        "activate actions.advance was rejected: {advance_step}"
    );
    assert_ne!(
        advance_step["hash"].as_str().expect("advance hash"),
        nav_hash,
        "advancing Bo must change state hash from nav_hash"
    );

    let bo_after = run_cmd(
        &mut engine,
        &format!(r#"{{"command": "state", "session": "{session}", "pointer": "/units/1"}}"#),
    );
    assert_eq!(
        bo_after["value"]["done"], true,
        "advancing Bo must mark Bo done: {bo_after}"
    );
    assert_ne!(
        bo_after["value"]["tile"], bo_tile_before,
        "advancing Bo must move Bo's tile: {bo_after}"
    );

    let saved = run_cmd(
        &mut engine,
        &format!(r#"{{"command": "save", "session": "{session}", "path": "tactics-ui.json"}}"#),
    );
    assert_eq!(saved["ticks"], 3);

    let verified = run_cmd(
        &mut engine,
        r#"{"command": "verify", "path": "tactics-ui.json"}"#,
    );
    assert_eq!(
        verified["ok"], true,
        "replay verification failed: {verified}"
    );
}

#[test]
fn game_capture_and_repl_respect_tactics_preview_registration() {
    let root = ScratchDir::new("capture-repl");
    let out_png = root.0.join("tactics.png");
    let capture_out = Catalog::builtin()
        .run_command(
            "tactics",
            GameCommand::Capture {
                common: Common::default(),
                tick: 0,
                out: out_png.clone(),
                size: [320, 180],
            },
        )
        .expect("game-capture tactics succeeded")
        .expect("game-capture returned JSON");
    assert_eq!(capture_out["game"], "tactics");
    let bytes = std::fs::read(&out_png).expect("read captured tactics PNG");
    assert!(
        bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.len() > 8,
        "captured tactics file is not a valid non-empty PNG ({} bytes)",
        bytes.len()
    );

    let with_previews = run_repl(
        &root.0,
        true,
        &[
            r#"{"command": "games"}"#,
            r#"{"command": "open", "game": "tactics", "seed": 1}"#,
            r#"{"command": "ui", "session": "s1"}"#,
        ],
    );
    assert_eq!(with_previews.len(), 3, "{with_previews:?}");
    assert_eq!(with_previews[0]["ok"], true, "{:?}", with_previews[0]);
    assert!(
        with_previews[0]["games"]
            .as_array()
            .expect("repl games array")
            .iter()
            .any(|g| g["name"] == "tactics"),
        "linterna repl --previews did not list tactics: {}",
        with_previews[0]
    );
    assert_eq!(with_previews[1]["ok"], true, "{:?}", with_previews[1]);
    assert_eq!(with_previews[1]["session"], "s1");
    assert_eq!(with_previews[2]["ok"], true, "{:?}", with_previews[2]);
    let repl_widgets = with_previews[2]["widgets"]
        .as_str()
        .expect("repl widgets string");
    assert!(
        !repl_widgets.is_empty()
            && repl_widgets.contains(&hex_id(END_TURN))
            && repl_widgets.contains("\"End turn\""),
        "repl --previews ui missing expected tactics widgets: {repl_widgets}"
    );

    let without_previews = run_repl(
        &root.0,
        false,
        &[
            r#"{"command": "games"}"#,
            r#"{"command": "open", "game": "tactics", "seed": 1}"#,
        ],
    );
    assert_eq!(without_previews.len(), 2, "{without_previews:?}");
    assert_eq!(without_previews[0]["ok"], true, "{:?}", without_previews[0]);
    assert!(
        !without_previews[0]["games"]
            .as_array()
            .expect("repl default games array")
            .iter()
            .any(|g| g["name"] == "tactics"),
        "linterna repl without --previews must exclude tactics: {}",
        without_previews[0]
    );
    assert_eq!(
        without_previews[1]["ok"], false,
        "linterna repl without --previews must reject opening tactics: {}",
        without_previews[1]
    );
    assert_eq!(
        without_previews[1]["error"]["code"], "unknown_game",
        "{}",
        without_previews[1]
    );
}

#[test]
fn mcp_previews_lists_tactics_and_serves_its_ui() {
    let root = ScratchDir::new("mcp");
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");
    runtime.block_on(async {
        let outcome: Result<(), String> = tokio::time::timeout(Duration::from_secs(30), async {
            let mut cmd = tokio::process::Command::new(env!("CARGO_BIN_EXE_linterna"));
            cmd.arg("mcp")
                .arg("--previews")
                .arg("--root")
                .arg(&root.0)
                .kill_on_drop(true);
            let transport = TokioChildProcess::new(cmd)
                .map_err(|e| format!("failed to spawn mcp child process: {e}"))?;
            let client: rmcp::service::RunningService<RoleClient, ()> = ()
                .serve(transport)
                .await
                .map_err(|e| format!("mcp handshake failed: {e}"))?;

            let body: Result<(), String> = async {
                let games_res = client
                    .peer()
                    .call_tool(
                        CallToolRequestParams::new("games").with_arguments(serde_json::Map::new()),
                    )
                    .await
                    .map_err(|e| format!("call games failed: {e}"))?;
                if games_res.is_error != Some(false) {
                    return Err(format!("games returned error: {games_res:?}"));
                }
                let games = games_res
                    .structured_content
                    .ok_or_else(|| "games missing structured_content".to_string())?;
                let game_list = games["games"]
                    .as_array()
                    .ok_or_else(|| format!("games payload missing games array: {games}"))?;
                if !game_list.iter().any(|g| g["name"] == "tactics") {
                    return Err(format!(
                        "linterna mcp --previews did not list tactics: {games}"
                    ));
                }

                let open_args = json!({"game": "tactics", "seed": 1})
                    .as_object()
                    .expect("open args object")
                    .clone();
                let open_res = client
                    .peer()
                    .call_tool(CallToolRequestParams::new("open").with_arguments(open_args))
                    .await
                    .map_err(|e| format!("call open failed: {e}"))?;
                if open_res.is_error != Some(false) {
                    return Err(format!("open returned error: {open_res:?}"));
                }
                let opened = open_res
                    .structured_content
                    .ok_or_else(|| "open missing structured_content".to_string())?;
                let session = opened["session"]
                    .as_str()
                    .ok_or_else(|| format!("open missing session id: {opened}"))?
                    .to_string();

                let ui_args = json!({"session": &session})
                    .as_object()
                    .expect("ui args object")
                    .clone();
                let ui_res = client
                    .peer()
                    .call_tool(CallToolRequestParams::new("ui").with_arguments(ui_args))
                    .await
                    .map_err(|e| format!("call ui failed: {e}"))?;
                if ui_res.is_error != Some(false) {
                    return Err(format!("ui returned error: {ui_res:?}"));
                }
                let ui_body = ui_res
                    .structured_content
                    .ok_or_else(|| "ui missing structured_content".to_string())?;
                let widgets = ui_body["widgets"]
                    .as_str()
                    .ok_or_else(|| format!("ui missing widgets string: {ui_body}"))?;
                if widgets.is_empty()
                    || !widgets.contains(&hex_id(END_TURN))
                    || !widgets.contains(&hex_id(pick(0)))
                    || !widgets.contains("\"End turn\"")
                {
                    return Err(format!(
                        "mcp ui missing expected tactics buttons: {widgets}"
                    ));
                }

                let step_args = json!({
                    "session": &session,
                    "ticks": 1,
                    "inputs": {"players": [{}], "ui": {"activate": "units.pick#1"}}
                })
                .as_object()
                .expect("step args object")
                .clone();
                let step_res = client
                    .peer()
                    .call_tool(CallToolRequestParams::new("step").with_arguments(step_args))
                    .await
                    .map_err(|e| format!("call step failed: {e}"))?;
                if step_res.is_error != Some(false) {
                    return Err(format!("step returned error: {step_res:?}"));
                }
                let stepped = step_res
                    .structured_content
                    .ok_or_else(|| "step missing structured_content".to_string())?;
                if stepped.get("ui_rejected").is_some() && stepped["ui_rejected"] != json!([]) {
                    return Err(format!("mcp step rejected ui action: {stepped}"));
                }

                let ui_after_args = json!({"session": &session})
                    .as_object()
                    .expect("ui args object")
                    .clone();
                let ui_after_res = client
                    .peer()
                    .call_tool(CallToolRequestParams::new("ui").with_arguments(ui_after_args))
                    .await
                    .map_err(|e| format!("call ui after pick failed: {e}"))?;
                if ui_after_res.is_error != Some(false) {
                    return Err(format!("ui after pick returned error: {ui_after_res:?}"));
                }
                let ui_after = ui_after_res
                    .structured_content
                    .ok_or_else(|| "ui after pick missing structured_content".to_string())?;
                let widgets_after = ui_after["widgets"]
                    .as_str()
                    .ok_or_else(|| format!("ui after pick missing widgets string: {ui_after}"))?;
                if !widgets_after.contains(&hex_id(ADVANCE))
                    || !widgets_after.contains("\"Advance\"")
                {
                    return Err(format!(
                        "mcp ui missing actions.advance after selecting Bo: {widgets_after}"
                    ));
                }
                Ok(())
            }
            .await;

            let _ = client.cancel().await;
            body
        })
        .await
        .expect("mcp test timed out after 30s");

        outcome.unwrap_or_else(|e| panic!("{e}"));
    });
}
