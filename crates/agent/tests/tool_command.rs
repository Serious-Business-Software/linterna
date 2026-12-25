//! The `tool` command (on-demand tools contract, rules 18, 19 and 21): its six actions against a window turned by hand,
//! what its errors say, its sizes, and the folders it may use.

use agent::{AgentError, Engine, ErrorCode, NoProgress, Registry, parse_command};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use tools::{History, Report, Status, Tool, Want, Window};

const NOW: Duration = Duration::from_secs(1_000);

/// The jump tool of the contract's seam.
const JUMP: &str = r#"{"title": "Jump", "game": "platformer", "blocks": [
  {"slider": "/jump_speed", "label": "Jump speed", "as": "fx_raw", "min": "0.1", "max": "1", "step": "0.01"},
  {"slider": "/gravity", "label": "Gravity", "as": "fx_raw", "min": "0.005", "max": "0.05", "step": "0.001"}]}"#;

fn jump() -> Value {
    serde_json::from_str(JUMP).unwrap()
}

/// A folder of its own for each call, with a root and a folder beside it, removed when dropped.
struct Rig {
    dir: PathBuf,
    engine: Engine,
}

impl Rig {
    fn new() -> Rig {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("agent-tool-{}-{n}", std::process::id()));
        std::fs::create_dir_all(dir.join("root")).unwrap();
        std::fs::create_dir_all(dir.join("out")).unwrap();
        let engine = Engine::with_root(Registry { entries: vec![] }, &dir.join("root")).unwrap();
        let engine = engine.with_unix_time(|| NOW);
        Rig { dir, engine }
    }

    fn window(&self, game: &str) -> Window {
        Window::start(&self.dir.join("root"), game, NOW).unwrap()
    }

    fn ask(&mut self, mut fields: Value) -> Result<Value, AgentError> {
        fields["command"] = json!("tool");
        let command = parse_command(&fields.to_string())?;
        let answer = self.engine.execute(command, &NoProgress)?;
        Ok(serde_json::to_value(answer).unwrap())
    }

    fn refused(&mut self, fields: Value) -> AgentError {
        self.ask(fields).unwrap_err()
    }

    /// Whether anything was written outside the root.
    fn wrote_outside(&self) -> bool {
        let count = |dir: &PathBuf| std::fs::read_dir(dir).unwrap().count();
        count(&self.dir) != 2 || count(&self.dir.join("out")) != 0
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The window takes the request it has and opens the tool, then the user makes one edit, which leaves it at `status`.
fn plays(window: &mut Window, status: Status) {
    let asked = window.turn(NOW).unwrap().expect("no request came");
    let Want::Open(tool) = asked.want else {
        panic!("not asked to open");
    };
    let config = json!({"jump_speed": 27525, "gravity": 1310});
    let mut history = History::new(&tool, &config, &config).unwrap();
    let opened = Report::of(&asked.tool, Status::Open, &history);
    window.answer(Some(opened)).unwrap();
    history.edit("/jump_speed", json!(31457)).unwrap();
    let report = Report {
        applied: status == Status::Done,
        ..Report::of(&asked.tool, status, &history)
    };
    window.tell(report).unwrap();
}

#[test]
fn a_tool_is_opened_read_reopened_closed_listed_and_deleted() {
    let mut rig = Rig::new();
    let mut window = rig.window("platformer");
    let name = window.name().to_string();
    let requested =
        json!({"response": "tool", "name": "jump", "status": "requested", "window": name});
    let answer = rig.ask(json!({"action": "open", "name": "jump", "tool": jump()}));
    assert_eq!(answer.unwrap(), requested);
    let result = json!({"action": "result", "name": "jump"});
    assert_eq!(rig.ask(result.clone()).unwrap(), requested);
    plays(&mut window, Status::Done);
    let edits = json!([{"path": "/jump_speed", "old": 27525, "new": 31457}]);
    let done = json!({"response": "tool", "name": "jump", "status": "done", "edits": edits, "applied": true,
        "window": name});
    assert_eq!(rig.ask(result.clone()).unwrap(), done);

    let reopen = json!({"action": "open", "name": "jump"});
    assert_eq!(rig.ask(reopen).unwrap(), requested);
    plays(&mut window, Status::Open);
    assert_eq!(rig.ask(result).unwrap()["status"], "open");
    let close = json!({"action": "close", "name": "jump", "window": name});
    assert_eq!(rig.ask(close).unwrap(), requested);
    assert_eq!(window.turn(NOW).unwrap().unwrap().want, Want::Close);

    let list = |game: &str| json!({"action": "list", "game": game});
    let tools = json!([{"name": "jump", "title": "Jump"}]);
    assert_eq!(
        rig.ask(list("platformer")).unwrap(),
        json!({"response": "tool", "tools": tools})
    );
    assert_eq!(rig.ask(list("pong")).unwrap()["tools"], json!([]));
    assert_eq!(
        rig.ask(json!({"action": "delete", "name": "jump"}))
            .unwrap(),
        json!({"response": "tool", "name": "jump", "deleted": true})
    );
    assert_eq!(
        rig.ask(json!({"action": "list"})).unwrap()["tools"],
        json!([])
    );
}

#[test]
fn preferences_are_merged_and_read() {
    let mut rig = Rig::new();
    let set = json!({"action": "prefs", "prefs": {"side": "left", "width": 480}});
    let answer = rig.ask(set).unwrap();
    let now = json!({"side": "left", "width": 480, "text_scale": 100, "number_style": "slider",
        "pause_on_open": false});
    assert_eq!(answer, json!({"response": "tool", "prefs": now}));
    let answer = rig.ask(json!({"action": "prefs", "prefs": {"side": null}}));
    assert_eq!(answer.unwrap()["prefs"]["side"], "right");
    assert_eq!(
        rig.ask(json!({"action": "prefs"})).unwrap()["prefs"]["width"],
        480
    );
}

/// Rule 19: what an agent sends and reads for the jump tool stays small, whatever the tool holds.
#[test]
fn requests_and_answers_are_small() {
    let mut rig = Rig::new();
    let mut window = rig.window("platformer");
    let open = json!({"command": "tool", "action": "open", "name": "jump", "tool": jump()});
    let reopen = json!({"command": "tool", "action": "open", "name": "jump"});
    assert!(open.to_string().len() < 400, "{}", open.to_string().len());
    assert!(reopen.to_string().len() < 80);
    let answer = rig.ask(open).unwrap().to_string();
    assert!(answer.len() < 120, "{answer}");
    plays(&mut window, Status::Done);
    for action in ["result", "open", "list"] {
        let mut ask = json!({"action": action});
        if action != "list" {
            ask["name"] = json!("jump");
        }
        let answer = rig.ask(ask).unwrap().to_string();
        assert!(answer.len() < 200, "{answer}");
        for text in ["blocks", "Gravity", "1310", "step"] {
            assert!(!answer.contains(text), "{answer}");
        }
    }
}

#[test]
fn with_no_window_the_tool_is_saved_and_the_error_says_how_to_get_one() {
    let mut rig = Rig::new();
    let _other = rig.window("pong");
    let open = json!({"action": "open", "name": "jump", "tool": jump()});
    let error = rig.refused(open);
    assert_eq!(error.code, ErrorCode::NoWindow);
    let root = rig.dir.canonicalize().unwrap().join("root");
    let root = root.display().to_string();
    for text in [
        "\"platformer\"",
        "saved",
        "debug build",
        "Play::tools",
        "\"dir\"",
        "pong-",
        root.as_str(),
    ] {
        assert!(error.message.contains(text), "{text}: {}", error.message);
    }
    let saved = rig.dir.join("root/tools/jump.tool.json");
    let saved = Tool::parse(&std::fs::read_to_string(saved).unwrap()).unwrap();
    assert_eq!(saved.title, "Jump");
    let error = rig.refused(json!({"action": "open", "name": "jump"}));
    assert_eq!(error.code, ErrorCode::NoWindow);
    assert!(!error.message.contains("saved"), "{}", error.message);
}

#[test]
fn a_window_is_chosen_from_the_ones_the_error_names() {
    let mut rig = Rig::new();
    let (a, b) = (rig.window("platformer"), rig.window("platformer"));
    let _other = rig.window("pong");
    let mut both = vec![a.name().to_string(), b.name().to_string()];
    both.sort();
    let mut open = json!({"action": "open", "name": "jump", "tool": jump()});
    let error = rig.refused(open.clone());
    assert_eq!((error.code, &error.valid), (ErrorCode::BadInputs, &both));
    assert!(error.message.contains("\"window\""), "{error}");
    open["window"] = json!("platformer-0");
    let error = rig.refused(open.clone());
    assert_eq!(error.valid, both);
    assert!(error.message.contains("platformer-0"), "{error}");
    open["window"] = json!(both[1]);
    assert_eq!(rig.ask(open).unwrap()["window"], both[1].as_str());
}

#[test]
fn what_is_wrong_with_a_request_is_said_with_the_choices() {
    let mut rig = Rig::new();
    let _window = rig.window("platformer");
    tools::Shelf::new(&rig.dir.join("root"))
        .save("run", &Tool::parse(JUMP).unwrap())
        .unwrap();
    let mut step = jump();
    step["blocks"][1]["step"] = json!("0");
    let mut kind = jump();
    kind["blocks"][0] = json!({"knob": "/jump_speed"});
    let cases = [
        (
            json!({"action": "open", "name": "jump", "tool": step}),
            "block 1, step",
            vec![],
        ),
        (
            json!({"action": "open", "name": "jump", "tool": kind}),
            "block 0",
            vec!["slider", "number", "toggle", "choice"],
        ),
        (
            json!({"action": "open", "name": "../x"}),
            "a-z, 0-9",
            vec![],
        ),
        (json!({"action": "result"}), "name: must be", vec![]),
        (
            json!({"action": "open", "name": "jump"}),
            "no saved tool",
            vec!["run"],
        ),
        (
            json!({"action": "delete", "name": "jump"}),
            "no saved tool",
            vec!["run"],
        ),
        (
            json!({"action": "result", "name": "run"}),
            "Open it first",
            vec![],
        ),
        (
            json!({"action": "prefs", "prefs": {"width": 9}}),
            "240 to 640",
            vec![],
        ),
    ];
    for (ask, says, valid) in cases {
        let error = rig.refused(ask.clone());
        assert_eq!(error.code, ErrorCode::BadInputs, "{ask}");
        assert!(error.message.contains(says), "{ask}: {error}");
        assert_eq!(error.valid, valid, "{ask}: {error}");
    }
    let error = rig.refused(json!({"action": "sing"}));
    assert!(error.message.contains("`prefs`"), "{error}");
}

/// Rule 21, by `..`, by an absolute path and by links.
#[test]
fn a_folder_outside_the_root_is_refused() {
    let mut rig = Rig::new();
    let out = rig.dir.join("out");
    std::os::unix::fs::symlink(&out, rig.dir.join("root/link")).unwrap();
    for dir in ["../out", "link", "..", out.to_str().unwrap()] {
        for action in ["open", "result", "close", "list", "delete", "prefs"] {
            let mut ask = json!({"action": action, "dir": dir});
            match action {
                "list" => {}
                "prefs" => ask["prefs"] = json!({"width": 300}),
                _ => ask["name"] = json!("jump"),
            }
            if action == "open" {
                ask["tool"] = jump();
            }
            let error = rig.refused(ask.clone());
            assert_eq!(error.code, ErrorCode::Path, "{ask}: {error}");
            assert_eq!(error.valid.len(), 1, "{error}");
        }
    }
    let error = rig.refused(json!({"action": "list", "dir": "nowhere"}));
    assert_eq!(error.code, ErrorCode::Path);
    assert!(error.message.contains("Play::tools"), "{error}");
    assert!(!rig.wrote_outside());
}

/// The folder is inside, and its `tools` or mailbox leads out.
#[test]
fn a_link_in_the_folder_leads_nowhere() {
    let mut rig = Rig::new();
    let (root, out) = (rig.dir.join("root"), rig.dir.join("out"));
    std::os::unix::fs::symlink(&out, root.join("tools")).unwrap();
    std::os::unix::fs::symlink(&out, root.join(".linterna")).unwrap();
    for ask in [
        json!({"action": "open", "name": "jump", "tool": jump()}),
        json!({"action": "prefs", "prefs": {"width": 300}}),
        json!({"action": "list"}),
    ] {
        let error = rig.refused(ask);
        assert_eq!(error.code, ErrorCode::Io, "{error}");
        assert!(error.message.contains("not a plain folder"), "{error}");
    }
    assert!(!rig.wrote_outside());
}

#[test]
fn a_folder_inside_the_root_is_used_and_the_config_is_left_alone() {
    let mut rig = Rig::new();
    let game = rig.dir.join("root/game");
    std::fs::create_dir_all(&game).unwrap();
    std::fs::write(game.join("config.json"), "{}").unwrap();
    let mut window = Window::start(&game, "platformer", NOW).unwrap();
    let ask = json!({"action": "open", "name": "jump", "tool": jump(), "dir": "game"});
    assert_eq!(rig.ask(ask).unwrap()["status"], "requested");
    plays(&mut window, Status::Done);
    assert_eq!(
        std::fs::read_to_string(game.join("config.json")).unwrap(),
        "{}"
    );
    assert!(game.join("tools/jump.tool.json").is_file());
    assert!(!rig.dir.join("root/tools").exists());
}

/// Unix time stays out of a session: with another clock everything a session answers is the same.
#[test]
fn a_session_never_hears_the_time() {
    let run = |time: u64| {
        let entries = vec![agent::entry::<pong::Pong>("{}", "Pong")];
        let engine = Engine::new(Registry { entries });
        let mut engine = engine.with_unix_time(move || Duration::from_secs(time));
        let lines = [
            r#"{"command": "open", "game": "pong", "seed": 7}"#,
            r#"{"command": "step", "session": "s1", "ticks": 200}"#,
            r#"{"command": "state", "session": "s1"}"#,
        ];
        lines.map(|line| {
            let command = parse_command(line).unwrap();
            let answer = engine.execute(command, &NoProgress).unwrap();
            serde_json::to_string(&answer).unwrap()
        })
    };
    assert_eq!(run(0), run(4_000_000_000));
}
