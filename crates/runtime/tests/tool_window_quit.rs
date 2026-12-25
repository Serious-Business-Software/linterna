//! A window that closes, loses its session, or takes the keys while a tool is open (contract rules 9, 12 and 22).

mod tool_panel_rig;
mod tool_window_rig;

use game::session::Session;
use game::{DrawList, Inputs};
use runtime::input::KeyCode;
use runtime::tool_panel::{APPLY, CANCEL, DISCARD, DONE, control, stepper};
use runtime::tool_window::TOOLS_KEY;
use tool_panel_rig::{JUMPS, SPEED, at, config, key, left, middle, tool, typed};
use tool_window_rig::Rig;
use tools::Status;

/// A window with `jump` open and the jumps set to 4, not applied.
fn edited() -> Rig<true> {
    let mut rig = Rig::new();
    rig.ask("jump", Some(&tool()));
    rig.click(stepper(JUMPS)[1]);
    assert_eq!(rig.live.config()[1], 4);
    rig
}

const ESCAPE: KeyCode = KeyCode::Escape;

#[test]
fn the_close_button_waits_for_unapplied_edits_only() {
    assert!(Rig::<true>::new().window.ask_quit(), "nothing is open");
    let mut rig = edited();
    assert!(!rig.window.ask_quit());
    assert!(!rig.frame(&[]).quit);
    rig.settle();
    assert!(!rig.click(CANCEL).quit);
    rig.settle();
    assert_eq!(rig.title(), Some("Jump"));
    assert!(!rig.window.ask_quit());
    rig.settle();
    assert!(rig.click(DISCARD).quit);
    // With everything written it closes with the next frame.
    let mut rig = edited();
    rig.click(APPLY);
    assert!(!rig.window.ask_quit());
    assert!(rig.frame(&[]).quit);
}

#[test]
fn escape_asks_only_where_it_would_close_the_window() {
    let press = [key(ESCAPE, true), key(ESCAPE, false)];
    // A game with a use for it gets it.
    let mut rig = edited();
    let frame = rig.frame(&press);
    assert_eq!((frame.events, frame.quit), (press.to_vec(), false));
    rig.window.set_escape_quits(true);
    let frame = rig.frame(&press);
    assert_eq!(frame.events, press[1..], "asked instead");
    assert!(!frame.quit && rig.title().is_some());
    rig.settle();
    assert!(rig.click(DONE).quit);
    assert_eq!(rig.files.config_text(), r#"[31457,4,false,"slow"]"#);
    // One that ends the typing of a number does no more than that.
    let mut rig = edited();
    rig.window.set_escape_quits(true);
    rig.click(control(JUMPS));
    rig.frame(&typed(KeyCode::Digit5, "5"));
    assert!(rig.window.has_keys());
    assert!(!rig.frame(&press).quit);
    assert!(!rig.window.has_keys());
    assert!(!rig.frame(&[]).quit);
    let gone = rig.window.panel().unwrap().history().unapplied();
    assert_eq!(gone[0].new, 4);
}

#[test]
fn a_loaded_save_offers_the_edits_and_then_closes_the_tool() {
    let mut rig = edited();
    let save = |jumps: u32| {
        let config = serde_json::json!([31457, jumps, true, "fast"]);
        let mut session = Session::from_json(config, 9, 60).unwrap();
        session.step(&Inputs::default());
        session
    };
    rig.live.load(save(9)).unwrap();
    rig.window.save_loaded(&mut rig.live, Some(&rig.watch));
    rig.settle();
    assert_eq!(rig.title(), Some("Jump"));
    rig.click(DISCARD);
    assert_eq!(rig.title(), None);
    assert_eq!(rig.live.config()[1], 9, "the save's own");
    assert_eq!(rig.live.session().tick_index(), 1);
    // Without edits it just closes.
    rig.ask("jump", Some(&tool()));
    rig.live.load(save(8)).unwrap();
    rig.window.save_loaded(&mut rig.live, Some(&rig.watch));
    rig.settle();
    assert_eq!(
        (rig.title(), rig.result("jump").status),
        (None, Status::Closed)
    );
}

#[test]
fn a_change_on_disk_is_the_open_tools_to_take() {
    let mut rig = Rig::<true>::new();
    assert!(!rig.window.poll_file(&mut rig.live, &mut rig.watch));
    rig.ask("jump", Some(&tool()));
    rig.live.step(&Inputs::default());
    rig.files
        .write("config.json", r#"[31457, 5, false, "slow"]"#);
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(9);
    let file = std::fs::File::options()
        .write(true)
        .open(rig.files.0.join("config.json"));
    file.unwrap().set_modified(later).unwrap();
    assert!(rig.window.poll_file(&mut rig.live, &mut rig.watch));
    assert_eq!(rig.live.config()[1], 5);
    assert_eq!(rig.live.session().tick_index(), 1, "no restart");
}

#[test]
fn a_drag_ends_when_the_console_opens() {
    let mut rig = Rig::<true>::new();
    rig.ask("jump", Some(&tool()));
    let slider = middle(rig.window.panel().unwrap(), control(SPEED));
    let far = [slider[0] + 40.0, slider[1]];
    rig.frame(&[at(slider), left(true), at(far)]);
    let shown = rig.live.config()[0].clone();
    assert_ne!(shown, config()[0]);
    rig.window.let_go();
    assert_eq!(rig.frame(&[]).events, [], "the game heard of no lost focus");
    assert_eq!(rig.window.panel().unwrap().history().unapplied().len(), 1);
    // The console had the release, so the slider follows the pointer no longer.
    rig.frame(&[at(slider)]);
    assert_eq!(rig.live.config()[0], shown);
}

#[test]
fn a_press_the_console_saw_the_end_of_is_not_kept_for_the_game() {
    let mut rig = Rig::<false>::new();
    (0..50).for_each(|_| _ = rig.live.step(&Inputs::default()));
    rig.ask("jump", Some(&tool()));
    rig.slow = std::time::Duration::from_millis(5);
    let events = tool_panel_rig::click(rig.window.panel().unwrap(), stepper(JUMPS)[1]);
    assert!(rig.frame(&events).hold);
    assert!(rig.frame(&[key(KeyCode::KeyW, true)]).hold);
    rig.window.let_go();
    let after = (0..100).map(|_| rig.frame(&[])).find(|frame| !frame.hold);
    assert_eq!(after.unwrap().events, []);
}

#[test]
fn a_window_that_ends_tells_the_agent_and_drops_the_edits() {
    let mut rig = edited();
    rig.ask("run", Some(&tool()));
    let Rig {
        window,
        man,
        caller,
        files,
        ..
    } = rig;
    let mut man = man;
    let now = std::time::Duration::from_secs(1001);
    let turns = std::thread::spawn(move || while man.turn(now) {});
    window.finish();
    turns.join().unwrap();
    let status = |name| caller.result(name, None, now).unwrap().status;
    assert_eq!(status("jump"), Status::Closed);
    assert_eq!(status("run"), Status::Refused);
    assert_eq!(files.config_text(), config().to_string());
}

#[test]
fn what_is_open_is_drawn_last_and_nothing_when_nothing_is() {
    let mut rig = Rig::<true>::new();
    let drawn = |rig: &mut Rig<true>| {
        let mut out = DrawList::default();
        rig.window.draw(&mut out);
        assert!(out.duplicate_ids().is_empty());
        out.items().len()
    };
    assert!(!rig.window.is_open() && drawn(&mut rig) == 0);
    rig.ask("jump", Some(&tool()));
    assert!(rig.window.is_open() && drawn(&mut rig) > 0);
    assert!(!rig.window.has_keys());
    rig.click(DONE);
    assert_eq!(drawn(&mut rig), 0);
    // The list.
    let mut rig = Rig::<true>::new();
    rig.shelf().save("jump", &tool()).unwrap();
    assert!(rig.window.handle_key(TOOLS_KEY, true, false));
    rig.settle();
    assert!(rig.window.is_open() && rig.window.has_keys() && drawn(&mut rig) > 0);
}
