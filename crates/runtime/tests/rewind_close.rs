//! Review round 2 (ML-11b): when the live session is replaced or stepped outside the rewind bar (a new session, a
//! loaded save, a config reload, a background tick), the runner closes the bar and drops the ghost, so no key seeks
//! the new session inside the old one's window and no ghost of another session plays on.

use game::Inputs;
use runtime::input::KeyCode;
use runtime::launch::{LiveSession, MemoryProfile, ScriptedClock};
use runtime::rewind::{REWIND_KEY, Rewind};

type Live = LiveSession<pong::Pong, MemoryProfile, ScriptedClock>;

fn live() -> Live {
    let config = serde_json::from_str(include_str!("../../pong/pong.json")).unwrap();
    LiveSession::live(config, 3, None, 60).unwrap()
}

#[test]
fn closing_drops_the_bar_and_the_ghost() {
    let mut live = live();
    for _ in 0..120 {
        live.step(&Inputs::default());
    }
    let mut rewind = Rewind::<pong::Pong>::new();
    rewind.handle_key(&mut live, REWIND_KEY, true);
    rewind.handle_key(&mut live, REWIND_KEY, false);
    assert!(rewind.is_scrubbing());
    rewind.close();
    assert!(!rewind.is_scrubbing());
    assert_eq!(rewind.bar(), None);

    rewind.handle_key(&mut live, REWIND_KEY, true);
    rewind.handle_key(&mut live, REWIND_KEY, false);
    rewind.handle_key(&mut live, KeyCode::ArrowLeft, true);
    rewind.handle_key(&mut live, KeyCode::ArrowLeft, false);
    rewind.handle_key(&mut live, KeyCode::Enter, true);
    assert!(rewind.ghost().is_some());
    rewind.close();
    assert!(rewind.ghost().is_none());
    assert!(!rewind.shows());
}
