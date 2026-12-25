//! What a panel still has going when something ends it: a drag, a held key, a number half typed (contract rules 6 and 9).

mod tool_panel_rig;

use game::WidgetId;
use runtime::input::{HostEvent, KeyCode};
use runtime::tool_panel::{Ask, DISCARD, DONE, PanelFrame, control};
use tool_panel_rig::{
    Files, JUMPS, Live, Panel, SPEED, VIEWPORT, at, click, config, frame_time, key, left, live,
    middle, typed,
};

struct Rig {
    _files: Files,
    live: Live<true>,
    panel: Panel<true>,
    frames: u64,
}

impl Rig {
    fn new() -> Rig {
        let (files, live) = (Files::new(), live());
        let panel = files.open(&live);
        Rig {
            _files: files,
            live,
            panel,
            frames: 0,
        }
    }

    fn frame(&mut self, events: &[HostEvent]) -> PanelFrame {
        self.frames += 1;
        let time = frame_time(self.frames);
        self.panel.frame(&mut self.live, events, VIEWPORT, || time)
    }

    fn click(&mut self, id: WidgetId) -> Vec<Ask> {
        let events = click(&self.panel, id);
        self.frame(&events).asks
    }

    /// Gives the panel the keyboard, on the speed's slider, and holds the right arrow.
    fn hold_arrow(&mut self) {
        self.panel.take_keys(true);
        self.frame(&[]);
        self.frame(&[key(KeyCode::ArrowRight, true)]);
        assert_ne!(self.live.config()[0], config()[0], "tried live");
        assert!(self.panel.history().unapplied().is_empty(), "not let go");
    }

    fn passes(&mut self, frames: u32) {
        (0..frames).for_each(|_| _ = self.frame(&[]));
    }
}

#[test]
fn done_with_an_arrow_key_still_held_applies_its_value() {
    let mut rig = Rig::new();
    rig.hold_arrow();
    // There is an edit to apply, though the key is still down.
    assert_eq!(rig.click(DONE), [Ask::Apply]);
    let edits = rig.panel.history().unapplied();
    assert_eq!(edits.len(), 1);
    assert_eq!(edits[0].new, rig.live.config()[0]);
    rig.passes(60);
    assert_eq!(rig.panel.history().unapplied(), edits, "the key is over");
    assert!(!rig.panel.is_done(), "it was not written yet");
    let file = serde_json::json!([edits[0].new, 3, false, "slow"]);
    assert!(rig.panel.applied(Ok(&file)));
    assert!(rig.panel.is_done());
}

#[test]
fn discard_with_an_arrow_key_still_held_gives_the_value_back() {
    let mut rig = Rig::new();
    rig.hold_arrow();
    assert!(!rig.panel.leave(&mut rig.live));
    rig.frame(&[]);
    rig.frame(&[key(KeyCode::ArrowRight, false)]);
    assert_eq!(rig.click(DISCARD), [Ask::Close]);
    assert_eq!(rig.live.config()[0], config()[0]);
    assert!(!rig.panel.is_done(), "closed and not done");
}

#[test]
fn giving_the_keys_back_ends_a_held_arrow_key() {
    let mut rig = Rig::new();
    rig.hold_arrow();
    rig.panel.take_keys(false);
    rig.frame(&[]);
    let now = rig.live.config()[0].clone();
    assert_eq!(rig.panel.history().unapplied().len(), 1);
    rig.passes(60);
    assert_eq!(rig.live.config()[0], now);
}

#[test]
fn leaving_ends_the_typing() {
    let mut rig = Rig::new();
    rig.click(control(JUMPS));
    let five = typed(KeyCode::Digit5, "5");
    rig.frame(&five);
    assert!(rig.panel.is_typing());
    // Nothing is unapplied: a number half typed is no edit yet.
    assert!(rig.panel.leave(&mut rig.live));
    assert!(!rig.panel.is_typing());

    // With an edit it asks, and the keys then typed are the game's again.
    let mut rig = Rig::new();
    rig.click(runtime::tool_panel::stepper(JUMPS)[1]);
    rig.click(control(JUMPS));
    rig.frame(&typed(KeyCode::Digit5, "5"));
    assert!(!rig.panel.leave(&mut rig.live));
    let five = typed(KeyCode::Digit5, "5");
    assert_eq!(rig.frame(&five).events, five);
    assert_eq!(rig.panel.history().unapplied()[0].new, 4);
}

#[test]
fn a_drag_going_on_in_the_frame_of_done_is_not_lost() {
    let mut rig = Rig::new();
    let slider = middle(&rig.panel, control(SPEED));
    let mut events = click(&rig.panel, DONE);
    // Nothing to apply, so Done closes at once, and in the same frame the slider is grabbed.
    events.extend([at(slider), left(true), at([slider[0] + 40.0, slider[1]])]);
    assert_eq!(rig.frame(&events).asks, [Ask::Close]);
    // So the window asks again whether it may close.
    assert!(!rig.panel.leave(&mut rig.live));
    assert_eq!(rig.panel.history().unapplied().len(), 1);
}
