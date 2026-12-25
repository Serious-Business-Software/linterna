//! What a window does with the requests in its mailbox (contract rules 18 and 20), written here by hand as any process
//! could write them.

mod shelf_rig;

use serde_json::{Value, json};
use shelf_rig::{Dir, tool};
use std::time::Duration;
use tools::{Asked, History, Report, Shelf, Status, Want, Window};

const LIVE: &str = ".linterna/live";

fn at(ms: u64) -> Duration {
    Duration::from_millis(1_000_000 + ms)
}

struct Rig(Dir, Window);

impl Rig {
    fn new() -> Rig {
        let dir = Dir::new();
        let window = Window::start(&dir.0, "pong", at(0)).unwrap();
        Rig(dir, window)
    }

    fn file(&self, part: &str, kind: &str) -> String {
        format!("{LIVE}/{}.{part}.{kind}.json", self.1.name())
    }

    fn put(&self, token: &str, text: &str) {
        self.0.write(&self.file(token, "request"), text);
    }

    fn turn(&mut self) -> Option<Asked> {
        self.1.turn(at(10)).unwrap()
    }

    fn result(&self, tool: &str) -> Value {
        serde_json::from_str(&self.0.text(&self.file(tool, "result"))).unwrap()
    }

    /// The mailbox's files besides the window's own.
    fn left(&self) -> usize {
        self.0.names(LIVE).len() - 1
    }
}

fn open(tool: &tools::Tool, name: &str) -> Report {
    let config = json!({"on": false});
    let history = History::new(tool, &config, &config).unwrap();
    Report::of(name, Status::Open, &history)
}

#[test]
fn a_saved_tool_opens_and_its_result_is_there_before_the_request_goes() {
    let mut rig = Rig::new();
    let speed = tool("Speed", "pong");
    Shelf::new(&rig.0.0).save("speed", &speed).unwrap();
    rig.put("r1", r#"{"tool": "speed", "action": "open"}"#);
    let want = Want::Open(speed.clone());
    let tool = "speed".to_string();
    assert_eq!(rig.turn(), Some(Asked { tool, want }));
    assert_eq!(
        (rig.turn(), rig.left()),
        (None, 1),
        "it waits for the answer"
    );
    rig.1.answer(Some(open(&speed, "speed"))).unwrap();
    let result = rig.result("speed");
    assert_eq!(
        (&result["status"], &result["request"]),
        (&json!("open"), &json!("r1"))
    );
    assert_eq!(rig.left(), 1);
}

#[test]
fn a_new_tool_is_saved_once_it_opened() {
    let mut rig = Rig::new();
    let shelf = Shelf::new(&rig.0.0);
    shelf.save("speed", &tool("Old", "pong")).unwrap();
    let ask = |rig: &Rig, token: &str| {
        let new = tool("New", "pong").to_json();
        rig.0.write(&rig.file(token, "tool"), &new);
        rig.put(token, r#"{"tool": "speed", "action": "open_new"}"#);
    };
    ask(&rig, "r1");
    rig.turn().unwrap();
    rig.1
        .answer(Some(Report::refused("speed", "cancelled")))
        .unwrap();
    assert_eq!(rig.result("speed")["reason"], "cancelled");
    assert_eq!(shelf.load("speed").unwrap().title, "Old");
    ask(&rig, "r2");
    rig.turn().unwrap();
    // What opened is saved, whatever the waiting file says by then.
    rig.0.write(&rig.file("r2", "tool"), "{}");
    rig.1
        .answer(Some(open(&tool("New", "pong"), "speed")))
        .unwrap();
    assert_eq!(shelf.load("speed").unwrap().title, "New");
    assert_eq!(rig.left(), 1);
}

#[test]
fn a_tool_that_does_not_read_is_refused_without_the_window() {
    let mut rig = Rig::new();
    rig.put("r1", r#"{"tool": "gone", "action": "open"}"#);
    rig.put("r2", r#"{"tool": "lost", "action": "open_new"}"#);
    rig.0.write(&rig.file("r3", "tool"), r#"{"title": "X"}"#);
    rig.put("r3", r#"{"tool": "bad", "action": "open_new"}"#);
    assert_eq!(rig.turn(), None);
    for (tool, why) in [
        ("gone", "no saved tool"),
        ("lost", "r2.tool.json"),
        ("bad", "game: is missing"),
    ] {
        let result = rig.result(tool);
        assert_eq!(result["status"], "refused");
        assert!(result["reason"].as_str().unwrap().contains(why), "{result}");
    }
    assert_eq!(rig.left(), 3);
}

#[test]
fn what_is_no_request_is_dropped() {
    let mut rig = Rig::new();
    let out = Dir::new();
    out.write("r", r#"{"tool": "x", "action": "close"}"#);
    rig.put("a", "{");
    rig.put("b", r#"{"tool": "../../secret", "action": "open"}"#);
    rig.put("c", r#"{"tool": "x", "action": "format"}"#);
    rig.put("d", r#"{"tool": "x", "action": "open", "path": "/etc"}"#);
    rig.put("e", &" ".repeat(100_000));
    #[cfg(unix)]
    std::os::unix::fs::symlink(out.path("r"), rig.0.path(&rig.file("f", "request"))).unwrap();
    assert_eq!((rig.turn(), rig.left()), (None, 0));
    assert_eq!(out.names(""), ["r"]);
    // Another window's request is not this one's.
    rig.0.write(&format!("{LIVE}/pong-0.a.request.json"), "{");
    assert_eq!((rig.turn(), rig.left()), (None, 1));
}

#[test]
fn a_flood_stops_neither_the_renewals_nor_a_good_request() {
    let mut rig = Rig::new();
    for i in 0..300 {
        rig.put(&format!("a{i}"), "[]");
    }
    std::thread::sleep(Duration::from_millis(20));
    rig.put("b", r#"{"tool": "x", "action": "close"}"#);
    assert_eq!(rig.turn(), None);
    assert!(rig.left() > 200, "a turn looks at a few of them");
    let found = (0..10).find_map(|_| rig.turn()).unwrap();
    assert_eq!((found.tool.as_str(), found.want), ("x", Want::Close));
}

#[test]
fn a_close_that_changes_nothing_keeps_the_last_result() {
    let mut rig = Rig::new();
    let close = r#"{"tool": "speed", "action": "close"}"#;
    rig.put("r1", close);
    rig.turn().unwrap();
    rig.1.answer(None).unwrap();
    assert_eq!(rig.result("speed")["reason"], "it is not open");
    let done = Report {
        status: Status::Done,
        ..open(&tool("Speed", "pong"), "speed")
    };
    rig.1.tell(done).unwrap();
    rig.put("r2", close);
    rig.turn().unwrap();
    rig.1.answer(None).unwrap();
    let result = rig.result("speed");
    assert_eq!(
        (&result["status"], &result["request"]),
        (&json!("done"), &json!("r2"))
    );
}

#[test]
fn a_window_that_slept_brings_its_open_tool_back() {
    let mut rig = Rig::new();
    rig.1.tell(open(&tool("Speed", "pong"), "speed")).unwrap();
    // A newer version of the open tool that was refused leaves this one open.
    rig.1.tell(Report::refused("speed", "no")).unwrap();
    let other = Window::start(&rig.0.0, "pong", at(60_000)).unwrap();
    assert_eq!(rig.0.names(LIVE), [format!("{}.json", other.name())]);
    rig.1.turn(at(60_100)).unwrap();
    assert_eq!(rig.result("speed")["status"], "open");
}

#[test]
fn a_window_that_ends_leaves_results_and_no_request() {
    let mut rig = Rig::new();
    rig.1.tell(open(&tool("Speed", "pong"), "speed")).unwrap();
    rig.put("r1", r#"{"tool": "speed", "action": "close"}"#);
    let Rig(dir, window) = rig;
    let result = format!("{}.speed.result.json", window.name());
    window.end();
    assert_eq!(dir.names(LIVE), [result]);
}
