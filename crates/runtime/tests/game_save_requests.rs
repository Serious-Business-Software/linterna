//! The window's decisions about save and load requests, and the toast that reports them.

use game::save::{SaveError, SaveInfo};
use game::{Event, TickCtx};
use runtime::game_saves::{QuickKey, SaveAction, save_actions, toast_lines};
use runtime::toast::Toasts;
use winit::keyboard::KeyCode;

static SLOTS: [&str; 2] = ["auto", "slot-1"];

fn requests() -> Vec<Event> {
    let mut ctx = TickCtx::new(1, 0);
    ctx.emit("coin", 0, 3);
    ctx.save_to(1);
    ctx.load_from(0);
    ctx.save_to(7);
    ctx.events().to_vec()
}

#[test]
fn tick_requests_become_actions_in_order() {
    assert_eq!(
        save_actions(&requests(), &SLOTS, None),
        [
            SaveAction::Save("slot-1"),
            SaveAction::Load("auto"),
            SaveAction::UnknownSlot(7)
        ]
    );
    assert!(save_actions(&[], &SLOTS, None).is_empty());
}

#[test]
fn quick_keys_come_after_the_tick_and_only_when_allowed() {
    assert_eq!(QuickKey::from_key(KeyCode::F5, true), Some(QuickKey::Save));
    assert_eq!(QuickKey::from_key(KeyCode::F8, true), Some(QuickKey::Load));
    assert_eq!(QuickKey::from_key(KeyCode::F5, false), None);
    assert_eq!(QuickKey::from_key(KeyCode::F9, true), None);
    let actions = save_actions(&requests()[..2], &SLOTS, Some(QuickKey::Load));
    assert_eq!(
        actions,
        [SaveAction::Save("slot-1"), SaveAction::Load("quick")]
    );
    assert_eq!(
        save_actions(&[], &[], Some(QuickKey::Save)),
        [SaveAction::Save("quick")]
    );
}

#[test]
fn toasts_say_what_happened_in_plain_words() {
    let info = SaveInfo {
        slot: "quick".into(),
        game_version: String::new(),
        state_version: 1,
        tick: 9,
        saved_at_ms: 0,
        label: "Round 3".into(),
    };
    let save = SaveAction::Save("quick");
    let load = SaveAction::Load("quick");
    assert_eq!(toast_lines(save, Ok(&info)), ["Saved", "quick: Round 3"]);
    let plain = SaveInfo {
        label: String::new(),
        ..info.clone()
    };
    assert_eq!(toast_lines(load, Ok(&plain)), ["Loaded", "quick"]);
    let missing = SaveError::NotFound("quick".into());
    assert_eq!(
        toast_lines(load, Err(&missing)),
        ["Not loaded", "No save in quick"]
    );
    let newer = SaveError::NewerState {
        found: 3,
        current: 2,
    };
    assert_eq!(
        toast_lines(load, Err(&newer)),
        ["Not loaded", "Made by a newer version of the game"]
    );
    let refused = SaveError::Store("disk full".into());
    assert_eq!(
        toast_lines(save, Err(&refused)),
        ["Not saved", "The device refused the save"]
    );
    assert_eq!(
        toast_lines(SaveAction::UnknownSlot(7), Err(&refused)),
        ["Not saved", "The game has no save slot 7"]
    );
}

#[test]
fn messages_queue_with_achievement_toasts() {
    let mut toasts = Toasts::default();
    toasts.push_message("Saved", "quick");
    assert_eq!(
        toasts.lines(),
        Some(["Saved".to_string(), "quick".to_string()])
    );
    assert_eq!(toasts.current(), None);
    assert!(toasts.is_shown());
    toasts.advance(runtime::toast::SHOW_NS);
    assert_eq!(toasts.lines(), None);
}
