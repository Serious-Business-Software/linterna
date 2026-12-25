//! What an agent asks of a window, and what it hears (contract rules 9, 17 and 18).

mod tool_panel_rig;
mod tool_window_rig;

use game::session::Session;
use runtime::launch::LiveSession;
use runtime::tool_panel::{CANCEL, DISCARD, stepper};
use tool_panel_rig::{JUMPS, config, tool};
use tool_window_rig::Rig;
use tools::{Status, Tool};

fn titled(title: &str) -> Tool {
    let title = title.into();
    Tool { title, ..tool() }
}

#[test]
fn a_tool_that_does_not_open_leaves_the_open_one_and_the_saved_one() {
    let mut rig = Rig::<true>::new();
    rig.ask("jump", Some(&tool()));
    rig.click(stepper(JUMPS)[1]);
    let bad = r#"{"title": "Bad", "game": "bench", "blocks": [{"toggle": "/9", "label": "x"}]}"#;
    rig.ask("jump", Some(&Tool::parse(bad).unwrap()));
    let answer = rig.result("jump");
    assert_eq!(answer.status, Status::Refused);
    assert!(answer.reason.unwrap().contains("/9"));
    assert_eq!(rig.title(), Some("Jump"));
    assert_eq!(rig.live.config()[1], 4, "no question, and nothing lost");
    assert_eq!(rig.shelf().load("jump").unwrap(), tool());
    assert_eq!(rig.notes[0][0], "Tool not opened");
}

#[test]
fn replacing_a_tool_asks_about_its_edits_and_the_agent_hears_the_answer() {
    let mut rig = Rig::<true>::new();
    rig.ask("jump", Some(&tool()));
    rig.click(stepper(JUMPS)[1]);
    rig.ask("run", Some(&titled("Run")));
    assert_eq!(rig.title(), Some("Jump"));
    assert_eq!(rig.result("run").status, Status::Requested);
    rig.click(CANCEL);
    let answer = rig.result("run");
    assert_eq!(answer.status, Status::Refused);
    assert!(answer.reason.unwrap().contains("kept"));
    assert!(rig.shelf().load("run").is_err());

    rig.ask("run", Some(&titled("Run")));
    rig.click(DISCARD);
    assert_eq!(rig.title(), Some("Run"));
    assert_eq!(rig.live.config(), &config());
    assert_eq!(rig.result("run").status, Status::Open);
    assert_eq!(rig.result("jump").status, Status::Closed);
}

#[test]
fn closing_follows_the_same_question() {
    let mut rig = Rig::<true>::new();
    rig.ask("jump", Some(&tool()));
    rig.click(stepper(JUMPS)[1]);
    let close = |rig: &mut Rig<true>| {
        let time = rig.time();
        rig.caller.close("jump", None, time).unwrap();
        rig.settle();
    };
    close(&mut rig);
    rig.click(CANCEL);
    let answer = rig.result("jump");
    assert_eq!((answer.status, rig.title()), (Status::Open, Some("Jump")));
    assert!(answer.reason.unwrap().contains("kept"));
    close(&mut rig);
    rig.click(DISCARD);
    assert_eq!(
        (rig.result("jump").status, rig.title()),
        (Status::Closed, None)
    );
    // Closing what is closed changes nothing.
    close(&mut rig);
    assert_eq!(rig.result("jump").status, Status::Closed);
}

#[test]
fn no_tool_opens_in_playback_and_the_agent_hears_why() {
    let mut rig = Rig::<true>::new();
    rig.live = LiveSession::playback(Session::from_json(config(), 5, 60).unwrap());
    rig.ask("jump", Some(&tool()));
    let answer = rig.result("jump");
    assert_eq!((answer.status, rig.title()), (Status::Refused, None));
    assert_eq!(rig.notes.len(), 1);
}
