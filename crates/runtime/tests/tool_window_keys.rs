//! F7 and the list of tools, and the question before unapplied edits go (contract rules 9, 16 and 23).

mod tool_panel_rig;
mod tool_window_rig;

use runtime::input::KeyCode;
use runtime::tool_panel::{APPLY, CANCEL, DISCARD, DONE, SAVE_BEFORE, control, stepper};
use runtime::tool_window::TOOLS_KEY;
use std::time::Duration;
use tool_panel_rig::{JUMPS, VIEWPORT, config, key, left, tool};
use tool_window_rig::Rig;
use tools::{Status, Tool};

/// A window whose game has the saved tools `jump` and `run`.
fn rig<const TUNES: bool>() -> Rig<TUNES> {
    let rig = Rig::new();
    for (name, title) in [("jump", "Jump"), ("run", "Run")] {
        let mut tool = tool();
        tool.title = title.into();
        rig.shelf().save(name, &tool).unwrap();
    }
    rig
}

/// Presses F7, and waits for what comes of it.
fn f7<const TUNES: bool>(rig: &mut Rig<TUNES>) {
    assert!(rig.window.handle_key(TOOLS_KEY, true, false));
    assert!(rig.window.handle_key(TOOLS_KEY, false, false));
    rig.settle();
}

/// A window with `jump` open and the jumps set to 4, not applied.
fn edited<const TUNES: bool>() -> Rig<TUNES> {
    let mut rig = rig();
    f7(&mut rig);
    rig.frame(&[key(KeyCode::Enter, true), key(KeyCode::Enter, false)]);
    rig.settle();
    rig.click(stepper(JUMPS)[1]);
    assert_eq!(rig.live.config()[1], 4);
    rig
}

#[test]
fn f7_lists_the_tools_then_opens_and_closes_the_last_one() {
    let mut rig = rig::<true>();
    f7(&mut rig);
    assert!(rig.window.list().is_some() && rig.title().is_none());
    // The list closes with F7 too.
    f7(&mut rig);
    assert!(rig.window.list().is_none());
    f7(&mut rig);
    rig.frame(&[key(KeyCode::ArrowDown, true), key(KeyCode::Enter, true)]);
    rig.settle();
    assert_eq!(rig.title(), Some("Run"));
    assert!(rig.window.list().is_none());
    f7(&mut rig);
    assert_eq!(rig.title(), None);
    f7(&mut rig);
    assert_eq!(rig.title(), Some("Run"));
    assert!(rig.notes.is_empty(), "{:?}", rig.notes);
}

#[test]
fn f7_without_a_tool_to_open_says_so() {
    let mut rig = Rig::<true>::new();
    f7(&mut rig);
    assert!(rig.window.list().is_none());
    assert_eq!(rig.notes[0][0], "No tools");
    // The last one was deleted: the next F7 lists what there is.
    let mut rig = self::rig::<true>();
    f7(&mut rig);
    rig.frame(&[key(KeyCode::Enter, true)]);
    rig.settle();
    f7(&mut rig);
    rig.shelf().delete("jump").unwrap();
    f7(&mut rig);
    assert_eq!((rig.title(), rig.notes.len()), (None, 1));
    f7(&mut rig);
    assert!(rig.window.list().is_some());
}

#[test]
fn a_held_f7_counts_once_and_a_quick_second_press_takes_it_back() {
    let mut rig = rig::<true>();
    assert!(rig.window.handle_key(TOOLS_KEY, true, false));
    for _ in 0..5 {
        assert!(rig.window.handle_key(TOOLS_KEY, true, true));
        rig.frame(&[]);
    }
    assert!(rig.window.list().is_some());
    f7(&mut rig);
    // Twice within a frame, before the list can have come.
    for _ in 0..2 {
        rig.window.handle_key(TOOLS_KEY, true, false);
        rig.window.handle_key(TOOLS_KEY, false, false);
    }
    rig.settle();
    assert!(rig.window.list().is_none() && rig.title().is_none());
    assert!(!rig.window.handle_key(KeyCode::KeyF, true, false));
}

#[test]
fn shift_f7_gives_the_keyboard_and_takes_it_back() {
    let mut rig = edited::<true>();
    let arrow = [key(KeyCode::ArrowUp, true), key(KeyCode::ArrowUp, false)];
    assert_eq!(rig.frame(&arrow).events, arrow);
    rig.window.set_shift(true);
    f7(&mut rig);
    assert!(rig.window.panel().unwrap().has_keys());
    assert_eq!(rig.frame(&arrow).events, []);
    f7(&mut rig);
    assert_eq!(rig.frame(&arrow).events, arrow);
    assert_eq!(rig.title(), Some("Jump"));
}

#[test]
fn closing_with_unapplied_edits_asks_first() {
    // Cancel keeps it all.
    let mut rig = edited::<true>();
    f7(&mut rig);
    assert_eq!(rig.title(), Some("Jump"));
    rig.click(CANCEL);
    assert_eq!(rig.title(), Some("Jump"));
    assert_eq!(rig.live.config()[1], 4);
    // Discard puts the game back.
    f7(&mut rig);
    rig.click(DISCARD);
    assert_eq!((rig.title(), rig.live.config()), (None, &config()));
    assert_eq!(rig.files.config_text(), config().to_string());
    // The question's Apply writes the file, and only then closes.
    let mut rig = edited::<true>();
    f7(&mut rig);
    rig.click(DONE);
    assert_eq!((rig.title(), &rig.live.config()[1]), (None, &4.into()));
    assert_eq!(rig.files.config_text(), r#"[31457,4,false,"slow"]"#);
}

#[test]
fn apply_writes_and_done_writes_and_closes() {
    let mut rig = edited::<true>();
    rig.click(APPLY);
    assert_eq!(rig.files.config_text(), r#"[31457,4,false,"slow"]"#);
    assert_eq!(rig.title(), Some("Jump"));
    // Nothing is left to ask about.
    f7(&mut rig);
    assert_eq!(rig.title(), None);
    let mut rig = edited::<true>();
    rig.click(DONE);
    assert_eq!(rig.title(), None);
    assert_eq!(rig.files.config_text(), r#"[31457,4,false,"slow"]"#);
}

#[test]
fn a_write_that_fails_keeps_the_tool_and_the_question() {
    let mut rig = edited::<true>();
    std::fs::remove_file(rig.files.0.join("config.json")).unwrap();
    f7(&mut rig);
    rig.click(DONE);
    let panel = rig.window.panel().expect("still open");
    assert_eq!(panel.history().unapplied().len(), 1);
    rig.click(DISCARD);
    assert_eq!((rig.title(), rig.live.config()), (None, &config()));
}

#[test]
fn a_game_that_does_not_retune_goes_back_after_the_panel_has_closed() {
    let mut rig = rig::<false>();
    (0..50).for_each(|_| _ = rig.live.step(&game::Inputs::default()));
    f7(&mut rig);
    rig.frame(&[key(KeyCode::Enter, true)]);
    rig.settle();
    rig.click(stepper(JUMPS)[1]);
    f7(&mut rig);
    rig.slow = Duration::from_millis(5);
    let discard = tool_panel_rig::click(rig.window.panel().unwrap(), DISCARD);
    let w = key(KeyCode::KeyW, true);
    let frame = rig.frame(&[&discard[..], std::slice::from_ref(&w)].concat());
    assert!(rig.title().is_none());
    assert!(frame.hold, "its inputs run again first");
    assert_eq!(frame.events, []);
    let frames = (0..100)
        .map(|_| rig.frame(&[]))
        .skip_while(|frame| frame.hold);
    let frame = frames.into_iter().next().unwrap();
    assert!(rig.live.rerun().is_none());
    // The key is still down, so the game gets it now.
    assert_eq!(frame.events, [w]);
    assert_eq!(rig.live.session().tick_index(), 50);
    assert_eq!(rig.live.config(), &config());
    assert!(rig.live.before_edits().is_none());
}

#[test]
fn a_tool_opens_under_the_pointer_that_is_there() {
    let mut rig = edited::<true>();
    let slider = tool_panel_rig::middle(rig.window.panel().unwrap(), stepper(JUMPS)[1]);
    rig.click(APPLY);
    f7(&mut rig);
    rig.frame(&[tool_panel_rig::at(slider)]);
    f7(&mut rig);
    assert_eq!(rig.title(), Some("Jump"));
    let press = [left(true), left(false)];
    assert_eq!(rig.frame(&press).events, [], "it never moved since");
    assert_eq!(VIEWPORT, [1280, 720]);
}

#[test]
fn a_tool_opens_is_saved_and_reports_its_edits() {
    let mut rig = Rig::<true>::new();
    rig.ask("jump", Some(&tool()));
    assert_eq!(rig.title(), Some("Jump"));
    assert_eq!(rig.result("jump").status, Status::Open);
    assert_eq!(rig.shelf().load("jump").unwrap(), tool());
    rig.click(stepper(JUMPS)[1]);
    let answer = rig.result("jump");
    assert_eq!((answer.edits.len(), answer.applied), (1, false));
    assert_eq!(answer.edits[0].new, 4);
    rig.click(DONE);
    let answer = rig.result("jump");
    assert_eq!((answer.status, answer.applied), (Status::Done, true));
    assert_eq!(answer.edits.len(), 1);
    // F7 has it from the shelf now.
    f7(&mut rig);
    assert_eq!(rig.title(), Some("Jump"));
}

#[test]
fn a_users_f7_takes_the_place_of_what_the_agent_waits_for() {
    let mut rig = Rig::<true>::new();
    rig.ask("jump", Some(&tool()));
    rig.click(stepper(JUMPS)[1]);
    rig.ask(
        "run",
        Some(&Tool {
            title: "Run".into(),
            ..tool()
        }),
    );
    f7(&mut rig);
    assert_eq!(rig.result("run").status, Status::Refused);
    rig.click(DISCARD);
    assert_eq!(rig.title(), None);
}

#[test]
fn the_game_before_the_edits_can_be_saved_until_the_tool_closes() {
    let mut rig = Rig::<true>::new();
    (0..5).for_each(|_| _ = rig.live.step(&game::Inputs::default()));
    // Short enough that the button below its one block shows.
    let one = r#"{"title": "One", "game": "bench", "blocks": [{"toggle": "/2"}]}"#;
    rig.ask("one", Some(&Tool::parse(one).unwrap()));
    rig.click(control(0));
    rig.click(SAVE_BEFORE);
    assert_eq!(rig.notes.len(), 1, "{:?}", rig.notes);
    let replay = std::path::Path::new(&rig.notes[0][1]).join("replay.json");
    assert!(replay.starts_with(&rig.files.0));
    let replay: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(replay).unwrap()).unwrap();
    assert_eq!(replay["config"], config());
    rig.click(DONE);
    assert!(rig.live.before_edits().is_none());
}

/// What Discard began goes on behind the list too, or the game would be held until it closes.
#[test]
fn the_list_does_not_stop_a_re_run() {
    let mut rig = rig::<false>();
    (0..400).for_each(|_| _ = rig.live.step(&game::Inputs::default()));
    f7(&mut rig);
    rig.frame(&[key(KeyCode::Enter, true)]);
    rig.settle();
    rig.click(stepper(JUMPS)[1]);
    f7(&mut rig);
    rig.shelf().delete("jump").unwrap();
    rig.slow = Duration::from_millis(5);
    rig.click(DISCARD);
    // The first finds that the last tool is gone, the second lists the others.
    f7(&mut rig);
    f7(&mut rig);
    assert!(rig.window.list().is_some());
    assert!(rig.live.rerun().is_some());
    (0..400).for_each(|_| _ = rig.frame(&[]));
    assert!(rig.window.list().is_some());
    assert!(rig.live.rerun().is_none());
}
