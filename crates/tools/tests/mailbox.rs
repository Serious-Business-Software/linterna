//! The mailbox between an agent and the windows of a game (contract rules 18 to 21, test 9), through both of its ends in one
//! process, with the time passed in.

mod shelf_rig;

use serde_json::{Value, json};
use shelf_rig::{Dir, tool};
use std::time::Duration;
use tools::{Caller, History, Report, Shelf, Status, ToolsError, Want, Window};

const LIVE: &str = ".linterna/live";

fn at(ms: u64) -> Duration {
    Duration::from_millis(1_000_000 + ms)
}

fn window(dir: &Dir, ms: u64) -> Window {
    Window::start(&dir.0, "pong", at(ms)).unwrap()
}

/// Takes the next request, which has to open a tool.
fn opened(window: &mut Window, ms: u64) -> (String, tools::Tool) {
    let asked = window.turn(at(ms)).unwrap().unwrap();
    match asked.want {
        Want::Open(tool) => (asked.tool, tool),
        want => panic!("{want:?}"),
    }
}

fn history(tool: &tools::Tool) -> History {
    let config = json!({"on": false});
    History::new(tool, &config, &config).unwrap()
}

#[test]
fn open_edit_apply_and_result() {
    let dir = Dir::new();
    let mut window = window(&dir, 0);
    let caller = Caller::new(&dir.0);
    let speed = tool("Speed", "pong");
    let answer = caller.open("speed", Some(&speed), None, at(10)).unwrap();
    assert_eq!(answer.status, Status::Requested);
    assert_eq!(answer.window.as_deref(), Some(window.name()));
    // The new file waits beside its request until it has opened.
    assert!(Shelf::new(&dir.0).load("speed").is_err());
    let status = |ms| caller.result("speed", None, at(ms)).unwrap();
    assert_eq!(status(20).status, Status::Requested);

    let (name, tool) = opened(&mut window, 30);
    assert_eq!((name.as_str(), &tool), ("speed", &speed));
    assert_eq!(status(30).status, Status::Requested, "not answered yet");
    let mut history = history(&tool);
    let report = Report::of("speed", Status::Open, &history);
    window.answer(Some(report)).unwrap();
    assert_eq!(status(40).status, Status::Open);
    assert_eq!(Shelf::new(&dir.0).load("speed").unwrap(), speed);
    assert_eq!(dir.names(LIVE).len(), 2, "the window and the result");

    history.edit("/on", json!(true));
    let report = |status, history: &History| Report::of("speed", status, history);
    window.tell(report(Status::Open, &history)).unwrap();
    let answer = status(50);
    let edit = json!([{"path": "/on", "old": false, "new": true}]);
    assert_eq!(serde_json::to_value(&answer.edits).unwrap(), edit);
    assert!(!answer.applied);
    history.applied(&json!({"on": true}));
    window.tell(report(Status::Done, &history)).unwrap();
    let answer = status(60);
    assert_eq!((answer.status, answer.applied), (Status::Done, true));
    // It stays readable once the window has gone.
    window.end();
    assert_eq!(status(9_000), answer);
}

#[test]
fn an_answer_is_small() {
    let dir = Dir::new();
    let mut window = window(&dir, 0);
    let caller = Caller::new(&dir.0);
    let answer = caller.open("speed", Some(&tool("Speed", "pong")), None, at(10));
    let text = serde_json::to_string(&answer.unwrap()).unwrap();
    let name = window.name();
    let whole = format!(r#"{{"name":"speed","status":"requested","window":"{name}"}}"#);
    assert_eq!(text, whole);
    let (_, tool) = opened(&mut window, 20);
    let mut history = history(&tool);
    history.edit("/on", json!(true));
    history.edit("/on", json!(false));
    history.edit("/on", json!(true));
    window
        .answer(Some(Report::of("speed", Status::Open, &history)))
        .unwrap();
    let answer = caller.result("speed", None, at(20)).unwrap();
    assert_eq!(answer.edits.len(), 1, "one entry a pointer");
}

#[test]
fn a_dead_window_is_no_window_and_its_files_go() {
    let dir = Dir::new();
    let mut dead = window(&dir, 0);
    let caller = Caller::new(&dir.0);
    let speed = tool("Speed", "pong");
    caller.open("speed", Some(&speed), None, at(10)).unwrap();
    opened(&mut dead, 20);
    let history = history(&speed);
    dead.answer(Some(Report::of("speed", Status::Open, &history)))
        .unwrap();
    assert_eq!(
        caller.result("speed", None, at(4_900)).unwrap().status,
        Status::Open
    );
    let answer = caller.result("speed", None, at(5_100)).unwrap();
    assert_eq!(answer.status, Status::Closed);
    assert!(answer.reason.unwrap().contains("gone"));

    // With no live window the tool is saved, and the error says how to start one.
    let error = caller.open("jump", Some(&tool("Jump", "pong")), None, at(5_200));
    let error = error.unwrap_err();
    let no_window = ToolsError::NoWindow {
        game: "pong".into(),
        saved: true,
    };
    assert_eq!(error, no_window);
    assert!(error.to_string().contains("Play::tools"), "{error}");
    assert!(error.to_string().contains("tuning-tools"), "{error}");
    assert_eq!(Shelf::new(&dir.0).load("jump").unwrap().title, "Jump");
    assert_eq!(dir.names(LIVE), Vec::<String>::new());
    let error = caller.close("jump", None, at(5_300)).unwrap_err();
    assert!(matches!(error, ToolsError::NoWindow { saved: false, .. }));

    // One that only slept comes back, with what it had open.
    dead.turn(at(60_000)).unwrap();
    assert_eq!(
        caller.result("speed", None, at(60_000)).unwrap().status,
        Status::Open
    );
}

#[test]
fn a_window_is_live_while_it_renews() {
    let dir = Dir::new();
    let mut window = window(&dir, 0);
    let caller = Caller::new(&dir.0);
    for second in 1..20 {
        window.turn(at(second * 1_000)).unwrap();
    }
    caller
        .open("speed", Some(&tool("Speed", "pong")), None, at(19_500))
        .unwrap();
    // Nor does a clock set back by an hour keep a window alive for that hour.
    let error = caller.open("speed", Some(&tool("Speed", "pong")), None, Duration::ZERO);
    assert!(error.is_err());
}

#[test]
fn of_two_windows_the_caller_names_one() {
    let dir = Dir::new();
    let (mut a, mut b) = (window(&dir, 0), window(&dir, 0));
    let other = Window::start(&dir.0, "platformer", at(0)).unwrap();
    assert_ne!(a.name(), b.name());
    let caller = Caller::new(&dir.0);
    let speed = tool("Speed", "pong");
    let mut both = vec![a.name().to_string(), b.name().to_string()];
    both.sort();
    let error = caller.open("speed", Some(&speed), None, at(10));
    assert_eq!(error, Err(ToolsError::Windows(both)));
    assert!(Shelf::new(&dir.0).load("speed").is_err());
    let answer = caller.open("speed", Some(&speed), Some(b.name()), at(10));
    assert_eq!(answer.unwrap().window.as_deref(), Some(b.name()));
    assert!(a.turn(at(20)).unwrap().is_none());
    opened(&mut b, 20);
    // Neither one of another game nor one that is not there.
    for name in [other.name(), "pong-0000", "../pong"] {
        let error = caller.open("speed", Some(&speed), Some(name), at(10));
        assert!(matches!(error, Err(ToolsError::NotLive(_))), "{name}");
    }
}

#[test]
fn two_agents_asking_at_once_are_taken_in_turn() {
    let dir = Dir::new();
    let mut window = window(&dir, 0);
    let (one, two) = (Caller::new(&dir.0), Caller::new(&dir.0));
    one.open("speed", Some(&tool("Speed", "pong")), None, at(10))
        .unwrap();
    // The file system's times order the requests.
    std::thread::sleep(Duration::from_millis(20));
    two.open("ball", Some(&tool("Ball", "pong")), None, at(10))
        .unwrap();
    let (name, first) = opened(&mut window, 20);
    assert_eq!(name, "speed");
    assert!(
        window.turn(at(30)).unwrap().is_none(),
        "one is answered first"
    );
    let first = history(&first);
    window
        .answer(Some(Report::of("speed", Status::Open, &first)))
        .unwrap();
    let (name, second) = opened(&mut window, 40);
    assert_eq!(name, "ball");
    // Opening it closes the first, and each keeps its own result.
    window
        .tell(Report::of("speed", Status::Closed, &first))
        .unwrap();
    let second = history(&second);
    window
        .answer(Some(Report::of("ball", Status::Open, &second)))
        .unwrap();
    let status = |name| one.result(name, None, at(50)).unwrap().status;
    assert_eq!(
        [status("speed"), status("ball")],
        [Status::Closed, Status::Open]
    );
}

#[test]
fn hostile_requests_are_dropped() {
    let dir = Dir::new();
    let mut window = window(&dir, 0);
    let put = |token: &str, text: &str| {
        let file = format!("{LIVE}/{}.{token}.request.json", window.name());
        dir.write(&file, text);
    };
    put("a", "{");
    put("b", r#"{"tool": "../../secret", "action": "open"}"#);
    put("c", r#"{"tool": "x", "action": "format"}"#);
    put("d", r#"{"tool": "x", "action": "open", "path": "/etc"}"#);
    put("e", &" ".repeat(100_000));
    assert!(window.turn(at(10)).unwrap().is_none());
    assert_eq!(dir.names(LIVE).len(), 1, "{:?}", dir.names(LIVE));
    {
        let out = Dir::new();
        out.write("r", r#"{"tool": "x", "action": "close"}"#);
        let link = format!("{LIVE}/{}.f.request.json", window.name());
        std::os::unix::fs::symlink(out.path("r"), dir.path(&link)).unwrap();
        assert!(window.turn(at(20)).unwrap().is_none());
        assert_eq!(dir.names(LIVE).len(), 1);
        assert_eq!(out.names(""), ["r"]);
    }
    // One among many is still found.
    for i in 0..300 {
        dir.write(&format!("{LIVE}/{}.x{i}.request.json", window.name()), "[]");
    }
    let caller = Caller::new(&dir.0);
    caller
        .open("speed", Some(&tool("Speed", "pong")), None, at(30))
        .unwrap();
    let found = (0..20).find_map(|_| window.turn(at(40)).unwrap());
    assert_eq!(found.unwrap().tool, "speed");
}

#[test]
fn a_linked_mailbox_is_refused() {
    let (dir, out) = (Dir::new(), Dir::new());
    std::os::unix::fs::symlink(&out.0, dir.path(".linterna")).unwrap();
    let error = Caller::new(&dir.0).result("speed", None, at(0));
    assert!(matches!(error, Err(ToolsError::File(..))), "{error:?}");
    assert_eq!(out.names(""), Vec::<String>::new());
}

#[test]
fn the_window_reads_the_tool_again() {
    let dir = Dir::new();
    let mut window = window(&dir, 0);
    let shelf = Shelf::new(&dir.0);
    shelf.save("speed", &tool("Good", "pong")).unwrap();
    let caller = Caller::new(&dir.0);
    caller
        .open("speed", Some(&tool("New", "pong")), None, at(10))
        .unwrap();
    let waiting = dir.names(LIVE);
    let waiting = waiting.iter().find(|n| n.ends_with(".tool.json")).unwrap();
    dir.write(&format!("{LIVE}/{waiting}"), r#"{"title": "Bad"}"#);
    // Refused without the window's help, and the saved one stays.
    assert!(window.turn(at(20)).unwrap().is_none());
    let answer = caller.result("speed", None, at(30)).unwrap();
    assert_eq!(answer.status, Status::Refused);
    assert!(answer.reason.unwrap().contains("game: is missing"));
    assert_eq!(shelf.load("speed").unwrap().title, "Good");
    assert_eq!(dir.names(LIVE).len(), 2);

    // What was opened is what is saved, whatever the waiting file says by then.
    caller
        .open("speed", Some(&tool("New", "pong")), None, at(40))
        .unwrap();
    let (_, new) = opened(&mut window, 50);
    let waiting = dir.names(LIVE);
    let waiting = waiting.iter().find(|n| n.ends_with(".tool.json")).unwrap();
    dir.write(&format!("{LIVE}/{waiting}"), r#"{"title": "Bad"}"#);
    window
        .answer(Some(Report::of("speed", Status::Open, &history(&new))))
        .unwrap();
    assert_eq!(shelf.load("speed").unwrap().title, "New");
}

#[test]
fn a_refused_or_cancelled_tool_replaces_nothing() {
    let dir = Dir::new();
    let mut window = window(&dir, 0);
    let shelf = Shelf::new(&dir.0);
    shelf.save("speed", &tool("Good", "pong")).unwrap();
    let caller = Caller::new(&dir.0);
    caller
        .open("speed", Some(&tool("New", "pong")), None, at(10))
        .unwrap();
    opened(&mut window, 20);
    window
        .answer(Some(Report::refused("speed", "cancelled")))
        .unwrap();
    let answer = caller.result("speed", None, at(30)).unwrap();
    assert_eq!(
        (answer.status, answer.reason.as_deref()),
        (Status::Refused, Some("cancelled"))
    );
    assert_eq!(shelf.load("speed").unwrap().title, "Good");
    assert_eq!(dir.names(LIVE).len(), 2);
}

#[test]
fn a_result_right_after_a_reopen_is_not_the_last_runs() {
    let dir = Dir::new();
    let mut window = window(&dir, 0);
    let shelf = Shelf::new(&dir.0);
    shelf.save("speed", &tool("Speed", "pong")).unwrap();
    let caller = Caller::new(&dir.0);
    let status = |ms| caller.result("speed", None, at(ms)).unwrap().status;
    assert!(matches!(
        caller.result("speed", None, at(5)),
        Err(ToolsError::NoResult(_))
    ));
    caller.open("speed", None, None, at(10)).unwrap();
    let (_, tool) = opened(&mut window, 20);
    let done = Report::of("speed", Status::Done, &history(&tool));
    window.answer(Some(done)).unwrap();
    assert_eq!(status(30), Status::Done);
    caller.open("speed", None, None, at(40)).unwrap();
    assert_eq!(status(40), Status::Requested);
    opened(&mut window, 50);
    // A close that found nothing to close leaves the result as it is.
    window.answer(Some(Report::refused("speed", "no"))).unwrap();
    caller.close("speed", None, at(60)).unwrap();
    let asked = window.turn(at(70)).unwrap().unwrap();
    assert_eq!((asked.tool.as_str(), asked.want), ("speed", Want::Close));
    window.answer(None).unwrap();
    assert_eq!(status(80), Status::Refused);
    let error = caller.open("nothing", None, None, at(90));
    assert_eq!(error, Err(ToolsError::NoTool("nothing".into())));
}

#[test]
fn a_discard_after_an_apply_keeps_the_applied_values() {
    let dir = Dir::new();
    let mut window = window(&dir, 0);
    let caller = Caller::new(&dir.0);
    caller
        .open("speed", Some(&tool("Speed", "pong")), None, at(10))
        .unwrap();
    let (_, tool) = opened(&mut window, 20);
    let mut history = history(&tool);
    window
        .answer(Some(Report::of("speed", Status::Open, &history)))
        .unwrap();
    history.edit("/on", json!(true));
    history.applied(&json!({"on": true}));
    history.edit("/on", json!(false));
    history.discard();
    window
        .tell(Report::of("speed", Status::Closed, &history))
        .unwrap();
    let answer = caller.result("speed", None, at(30)).unwrap();
    assert_eq!(answer.edits.len(), 1);
    assert_eq!(answer.edits[0].new, Value::Bool(true));
    assert!(answer.applied);
}

#[test]
fn a_games_name_need_be_no_file_name() {
    let dir = Dir::new();
    let window = Window::start(&dir.0, "../a b.c", at(0)).unwrap();
    let caller = Caller::new(&dir.0);
    let answer = caller.open("x", Some(&tool("X", "../a b.c")), None, at(10));
    assert_eq!(answer.unwrap().window.as_deref(), Some(window.name()));
}

/// A name that is a path reaches no file, whatever is asked.
#[test]
fn the_caller_refuses_a_name_with_a_path_in_it() {
    let dir = Dir::new();
    let window = window(&dir, 0);
    let caller = Caller::new(&dir.0);
    let speed = tool("Speed", "pong");
    for name in ["../speed", "a/b", "a.b", ""] {
        for error in [
            caller.open(name, Some(&speed), None, at(10)),
            caller.open(name, None, None, at(10)),
            caller.close(name, None, at(10)),
            caller.result(name, None, at(10)),
        ] {
            let error = error.unwrap_err().to_string();
            assert!(error.starts_with("name: "), "{error}");
        }
    }
    assert_eq!(dir.names(LIVE), [format!("{}.json", window.name())]);
    assert_eq!(dir.names(""), [".linterna"]);
}
