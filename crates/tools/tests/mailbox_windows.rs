//! Which windows are live (contract rule 20): each renews a file of its own, and the next to come removes the files of the
//! dead.

mod shelf_rig;

use shelf_rig::Dir;
use std::time::Duration;
use tools::{ToolsError, Window};

const LIVE: &str = ".linterna/live";

fn at(ms: u64) -> Duration {
    Duration::from_millis(1_000_000 + ms)
}

fn start(dir: &Dir, ms: u64) -> Window {
    Window::start(&dir.0, "pong", at(ms)).unwrap()
}

fn file(window: &Window) -> String {
    format!("{}.json", window.name())
}

#[test]
fn a_window_renews_its_file_each_second_and_removes_it() {
    let dir = Dir::new();
    let mut window = start(&dir, 0);
    let path = format!("{LIVE}/{}", file(&window));
    let first = dir.text(&path);
    window.turn(at(900)).unwrap();
    assert_eq!(dir.text(&path), first);
    window.turn(at(1_000)).unwrap();
    assert_ne!(dir.text(&path), first);
    assert_eq!(dir.names(LIVE).len(), 1);
    window.end();
    assert!(dir.names(LIVE).is_empty());
}

#[test]
fn the_next_window_removes_the_files_of_the_dead() {
    let dir = Dir::new();
    let mut live = start(&dir, 0);
    let dead = start(&dir, 0);
    let ended = start(&dir, 0);
    for of in [&dead, &ended, &live] {
        let name = of.name();
        dir.write(&format!("{LIVE}/{name}.speed.result.json"), "{}");
        dir.write(&format!("{LIVE}/{name}.json.1234.tmp"), "{}");
    }
    dir.write(&format!("{LIVE}/notes"), "mine");
    ended.end();
    live.turn(at(3_000)).unwrap();
    let next = start(&dir, 5_100);
    let mut left = vec![
        file(&live),
        file(&next),
        format!("{}.speed.result.json", live.name()),
        format!("{}.json.1234.tmp", live.name()),
        "notes".to_string(),
    ];
    left.sort();
    assert_eq!(dir.names(LIVE), left);
}

#[test]
fn a_file_that_is_no_window_is_a_dead_one() {
    let dir = Dir::new();
    let future = r#"{"game": "pong", "renewed": 99999999999999}"#;
    for (name, text) in [
        ("a", "{"),
        ("b", "[]"),
        ("c", future),
        ("d", &" ".repeat(9_999)),
    ] {
        dir.write(&format!("{LIVE}/{name}.json"), text);
    }
    std::fs::create_dir(dir.path(&format!("{LIVE}/e.json"))).unwrap();
    let window = start(&dir, 0);
    assert_eq!(dir.names(LIVE), ["e.json".to_string(), file(&window)]);
}

#[test]
fn a_games_name_makes_no_path() {
    let dir = Dir::new();
    let window = Window::start(&dir.0, "../a b.c/\u{dc}", at(0)).unwrap();
    assert_eq!(dir.names(LIVE), [file(&window)]);
    assert_eq!(dir.names(""), [".linterna"]);
    assert!(
        window.name().starts_with("---a-b-c---"),
        "{}",
        window.name()
    );
    assert_ne!(window.name(), start(&dir, 0).name());
}

#[cfg(unix)]
#[test]
fn a_linked_mailbox_is_refused() {
    let (dir, out) = (Dir::new(), Dir::new());
    std::os::unix::fs::symlink(&out.0, dir.path(".linterna")).unwrap();
    let error = Window::start(&dir.0, "pong", at(0)).unwrap_err();
    assert!(matches!(error, ToolsError::File(..)), "{error:?}");
    assert!(out.names("").is_empty());
}
