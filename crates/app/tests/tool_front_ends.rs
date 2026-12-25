//! Conformance test 10 of the on-demand tools contract: the guide's `tool` examples answer the same through the library,
//! the REPL and MCP, with a Pong window that has everything but the window. And the whole loop as an agent sees it.

use agent::{Engine, NoProgress, parse_command};
use game::WidgetId;
use game::session::Session;
use pong::Pong;
use rmcp::model::CallToolRequestParams;
use rmcp::service::RunningService;
use rmcp::transport::TokioChildProcess;
use rmcp::{RoleClient, ServiceExt};
use runtime::config::{Common, ConfigWatch};
use runtime::input::{DeviceEvent, HostEvent, MouseButton};
use runtime::launch::{LiveSession, MemoryProfile, ScriptedClock};
use runtime::tool_panel::{DONE, UNDO, stepper};
use runtime::tool_window::ToolWindow;
use runtime::tool_window::mail::Mailman;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const SCREEN: [u32; 2] = [1280, 720];
const CONFIG: &str = include_str!("../../pong/pong.json");

fn unix_time() -> Duration {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap()
}

/// A folder of its own for each call, removed when dropped.
struct Dir(PathBuf);

impl Dir {
    fn new() -> Dir {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("app-tool-{}-{n}", std::process::id()));
        std::fs::create_dir_all(dir.join("tools")).unwrap();
        // Steppers, so that one click is one step.
        std::fs::write(
            dir.join("tools/prefs.json"),
            r#"{"number_style": "stepper"}"#,
        )
        .unwrap();
        std::fs::write(dir.join("config.json"), CONFIG).unwrap();
        Dir(dir.canonicalize().unwrap())
    }

    fn config(&self) -> String {
        std::fs::read_to_string(self.0.join("config.json")).unwrap()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The user's side: Pong being played, its tools thread turned by hand once a frame.
struct Player {
    live: LiveSession<Pong, MemoryProfile, ScriptedClock>,
    watch: ConfigWatch,
    window: ToolWindow<Pong>,
    man: Mailman,
    frames: u64,
}

impl Player {
    fn new(dir: &Path) -> Player {
        let session = Session::from_json(serde_json::from_str(CONFIG).unwrap(), 5, 60).unwrap();
        let (mail, man) = Mailman::new(dir, "pong");
        let common = Common {
            config: Some(dir.join("config.json")),
            ..Common::default()
        };
        let mut player = Player {
            live: LiveSession::from_session(session, None, 60).unwrap(),
            watch: ConfigWatch::new(CONFIG, common),
            window: ToolWindow::new(dir, mail),
            man,
            frames: 0,
        };
        player.frames(&[]);
        player
    }

    /// `events` in one frame, then enough frames for the letters to come and go.
    fn frames(&mut self, events: &[HostEvent]) {
        for i in 0..5 {
            self.frames += 1;
            let time = Duration::from_micros(self.frames * 16_667);
            let events = if i == 0 { events } else { &[] };
            let watch = Some(&mut self.watch);
            self.window
                .frame(&mut self.live, watch, events, SCREEN, || time);
            assert!(self.man.turn(unix_time()));
        }
    }

    fn click(&mut self, id: WidgetId) {
        let panel = self.window.panel().expect("no tool is open");
        let view = game::View {
            center: game::WorldPos::default(),
            half_height: game::Fx::ONE,
        };
        let (layout, _) = panel.host().layout(panel.tree(), &view);
        let [x, y, w, h] = layout.rect(id).unwrap().to_px();
        let at = [(x + w / 2) as f32, (y + h / 2) as f32];
        let events = [
            DeviceEvent::Pointer(at),
            DeviceEvent::MouseButton(MouseButton::Left, true),
            DeviceEvent::MouseButton(MouseButton::Left, false),
        ];
        self.frames(&events.map(HostEvent::Device));
    }

    fn title(&self) -> Option<&str> {
        Some(&self.window.panel()?.tool().title)
    }
}

/// The guide's examples that need a window: each command, and the answer shown for it, if one is.
fn examples() -> Vec<(Value, Option<Value>)> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/AGENT-INTERFACE.md");
    let guide = std::fs::read_to_string(path).unwrap();
    let mut examples: Vec<(Value, Option<Value>)> = Vec::new();
    for block in guide.split("```json with a window\n").skip(1) {
        let block = block.split("```").next().unwrap();
        let value: Value = serde_json::from_str(block).unwrap();
        if value.get("command").is_some() {
            examples.push((value, None));
        } else {
            let last = examples
                .last_mut()
                .expect("an answer comes after a command");
            assert!(last.1.replace(value).is_none(), "two answers");
        }
    }
    examples
}

/// Asks everything the guide shows, while the user opens what comes, takes one step up and presses Done.
fn plays_the_guide(dir: &Dir, mut ask: impl FnMut(&Value) -> Value) -> Vec<Value> {
    let mut player = Player::new(&dir.0);
    let mut tuned = false;
    let mut answers = Vec::new();
    for (command, _) in examples() {
        let answer = ask(&command);
        player.frames(&[]);
        if answer["status"] == "open" && !tuned {
            tuned = true;
            player.click(stepper(0)[1]);
            player.click(DONE);
        }
        // A window's name ends in a token of its own.
        let window = answer["window"].as_str().map(|w| w.len());
        let mut answer = answer;
        if window == Some("pong-9f3a61c2".len()) {
            answer["window"] = json!("pong-9f3a61c2");
        }
        answers.push(answer);
    }
    assert!(tuned && player.title().is_none());
    assert_eq!(
        dir.config(),
        CONFIG.replace("\"ball_speed\": \"12\"", "\"ball_speed\": \"12.5\"")
    );
    answers
}

fn library(engine: &mut Engine, command: &Value) -> Value {
    let command = parse_command(&command.to_string()).unwrap();
    let answer = engine.execute(command, &NoProgress);
    serde_json::to_value(answer.unwrap_or_else(|e| panic!("{e}"))).unwrap()
}

fn engine(dir: &Dir) -> Engine {
    Engine::with_root(app::registry::agent_registry(), &dir.0).unwrap()
}

fn through_library() -> Vec<Value> {
    let dir = Dir::new();
    let mut engine = engine(&dir);
    plays_the_guide(&dir, |command| library(&mut engine, command))
}

/// Ends the server when dropped, even if the test panics.
struct Repl(Child);

impl Drop for Repl {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn through_repl() -> Vec<Value> {
    let dir = Dir::new();
    let mut child = Command::new(env!("CARGO_BIN_EXE_linterna"))
        .args(["repl", "--root"])
        .arg(&dir.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let _repl = Repl(child);
    plays_the_guide(&dir, |command| {
        writeln!(stdin, "{command}").unwrap();
        let mut line = String::new();
        stdout.read_line(&mut line).unwrap();
        let mut answer: Value = serde_json::from_str(&line).unwrap();
        let ok = answer.as_object_mut().unwrap().remove("ok");
        assert_eq!(ok, Some(json!(true)), "{command}: {line}");
        answer
    })
}

fn through_mcp() -> Vec<Value> {
    let dir = Dir::new();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let client: RunningService<RoleClient, ()> = runtime.block_on(async {
        let mut server = tokio::process::Command::new(env!("CARGO_BIN_EXE_linterna"));
        server.arg("mcp").arg("--root").arg(&dir.0);
        ().serve(TokioChildProcess::new(server).unwrap())
            .await
            .unwrap()
    });
    let answers = plays_the_guide(&dir, |command| {
        let mut fields = command.as_object().unwrap().clone();
        assert_eq!(fields.remove("command"), Some(json!("tool")));
        let call = CallToolRequestParams::new("tool").with_arguments(fields);
        let answer = runtime.block_on(client.peer().call_tool(call)).unwrap();
        assert_eq!(answer.is_error, Some(false), "{command}: {answer:?}");
        answer.structured_content.unwrap()
    });
    runtime.block_on(client.cancel()).unwrap();
    answers
}

#[test]
fn the_guides_tool_examples_answer_the_same_through_every_front_end() {
    let shown = examples();
    let asked = |action: &str| shown.iter().any(|(c, _)| c["action"] == action);
    for action in ["open", "result", "close", "list", "delete"] {
        assert!(asked(action), "the guide has no example of {action}");
    }
    let (library, repl, mcp) = (through_library(), through_repl(), through_mcp());
    assert_eq!(library, repl);
    assert_eq!(library, mcp);
    for ((command, shown), answer) in shown.iter().zip(&library) {
        if let Some(shown) = shown {
            assert_eq!(answer, shown, "{command}");
        }
    }
}

/// Opens a tool, waits, and reads what the user did, whatever they did on the way.
#[test]
fn an_agent_hears_what_the_user_did_through_the_whole_loop() {
    let dir = Dir::new();
    let mut engine = engine(&dir);
    let mut ask = |fields: Value| {
        let mut command = fields;
        command["command"] = json!("tool");
        library(&mut engine, &command)
    };
    let mut player = Player::new(&dir.0);
    let slider = |at: &str| {
        json!({"title": "Ball", "game": "pong", "blocks": [
            {"slider": at, "as": "fx_text", "min": "4", "max": "24", "step": "0.5"}]})
    };
    let result = json!({"action": "result", "name": "ball"});

    // The first try names a value the config lacks. The agent hears so, and nothing was saved.
    ask(json!({"action": "open", "name": "ball", "tool": slider("/ball/speed")}));
    assert_eq!(ask(result.clone())["status"], "requested");
    player.frames(&[]);
    let answer = ask(result.clone());
    assert_eq!(answer["status"], "refused");
    let reason = answer["reason"].as_str().unwrap();
    assert!(reason.contains("/ball/speed"), "{reason}");
    assert_eq!(ask(json!({"action": "list"}))["tools"], json!([]));

    // The second opens, and `result` follows the user as they go.
    ask(json!({"action": "open", "name": "ball", "tool": slider("/ball_speed")}));
    player.frames(&[]);
    assert_eq!(player.title(), Some("Ball"));
    let answer = ask(result.clone());
    assert_eq!(
        (&answer["status"], answer.get("edits")),
        (&json!("open"), None)
    );
    player.click(stepper(0)[1]);
    player.click(stepper(0)[1]);
    player.click(UNDO);
    player.click(stepper(0)[1]);
    let answer = ask(result.clone());
    let edits = json!([{"path": "/ball_speed", "old": "12", "new": "13"}]);
    assert_eq!(
        (&answer["status"], &answer["edits"]),
        (&json!("open"), &edits)
    );
    assert_eq!(answer.get("applied"), None, "the file lacks them");
    assert_eq!(dir.config(), CONFIG);

    player.click(DONE);
    let answer = ask(result.clone());
    assert_eq!(
        (&answer["status"], &answer["edits"]),
        (&json!("done"), &edits)
    );
    assert_eq!(answer["applied"], true);
    assert_eq!(player.live.config()["ball_speed"], "13");
    assert!(dir.config().contains("\"ball_speed\": \"13\""));
    // It stays so for as long as the window does, and does not report the last run after a reopen.
    player.frames(&[]);
    assert_eq!(ask(result.clone()), answer);
    ask(json!({"action": "open", "name": "ball"}));
    assert_eq!(ask(result.clone())["status"], "requested");
    player.frames(&[]);
    let answer = ask(result.clone());
    assert_eq!(
        (&answer["status"], answer.get("edits")),
        (&json!("open"), None)
    );
    ask(json!({"action": "close", "name": "ball"}));
    player.frames(&[]);
    assert_eq!(ask(result)["status"], "closed");
}
