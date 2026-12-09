//! The debug overlay's key and meter: F3 shows and hides it once per press and never reaches the game's input, a
//! game can turn the key off, and toggling it changes no state hash, no recorded input and no replay.

use fixed::StateHash;
use game::session::Session;
use game::{DrawList, Game, Space};
use pong::{Pong, PongConfig};
use render::present::Camera;
use runtime::bindings::ActionMap as LegacyMap;
use runtime::input::{DeviceEvent as D, KeyCode, RunnerInput, import_legacy};
use runtime::overlay::{DebugOverlay, OVERLAY_KEY, OverlayMeter};

#[test]
fn the_key_is_f3() {
    assert_eq!(OVERLAY_KEY, KeyCode::F3);
}

#[test]
fn f3_toggles_once_per_press_and_is_taken() {
    let mut overlay = DebugOverlay::new(false, true);
    assert!(!overlay.is_shown());
    assert!(overlay.key_enabled());
    assert!(overlay.takes(&D::Key(KeyCode::F3, true)));
    assert!(overlay.is_shown());
    assert!(
        overlay.takes(&D::Key(KeyCode::F3, true)),
        "a held key repeats"
    );
    assert!(overlay.is_shown(), "a held key toggles once");
    assert!(overlay.takes(&D::Key(KeyCode::F3, false)));
    assert!(overlay.is_shown());
    assert!(overlay.takes(&D::Key(KeyCode::F3, true)));
    assert!(!overlay.is_shown());
    assert!(overlay.takes(&D::Key(KeyCode::F3, false)));
    for other in [
        D::Key(KeyCode::F9, true),
        D::Key(KeyCode::KeyW, true),
        D::Key(KeyCode::F2, true),
    ] {
        assert!(!overlay.takes(&other), "{other:?} goes to the game");
    }
    assert!(!overlay.is_shown());
}

#[test]
fn with_the_key_off_f3_goes_to_the_game() {
    let mut overlay = DebugOverlay::new(false, false);
    assert!(!overlay.key_enabled());
    assert!(!overlay.takes(&D::Key(KeyCode::F3, true)));
    assert!(!overlay.takes(&D::Key(KeyCode::F3, false)));
    assert!(!overlay.is_shown());
    let mut on = DebugOverlay::new(true, false);
    assert!(on.is_shown(), "a game can start it shown with no key");
    assert!(!on.takes(&D::Key(KeyCode::F3, true)));
    assert!(on.is_shown());
    on.toggle();
    assert!(!on.is_shown());
}

#[test]
fn the_meter_times_ticks_and_counts_them_each_second() {
    let mut meter = OverlayMeter::default();
    let none = meter.stats(0, StateHash::default(), 0);
    assert_eq!(none.ticks_per_second, 0);
    assert_eq!(none.tick_ns, 0);
    for frame in 0..60u64 {
        meter.tick(100_000 + frame * 1_000);
        if frame % 2 == 0 {
            meter.tick(300_000);
        }
        meter.frame(1_000_000_000 / 60 + 1);
    }
    let stats = meter.stats(
        90,
        StateHash {
            a: 0xdead_beef,
            b: 1,
        },
        12,
    );
    assert_eq!(stats.ticks_per_second, 90, "90 ticks in just over a second");
    assert_eq!(stats.tick_ns, 144_000, "the median tick");
    assert_eq!(stats.frame.count, 60);
    assert_eq!(stats.frame.median_ns, 16_666_667);
    assert_eq!(stats.tick, 90);
    assert_eq!(stats.draw_items, 12);
    assert_eq!(stats.hash.a, 0xdead_beef);
    meter.frame(500_000_000);
    assert_eq!(
        meter.stats(0, StateHash::default(), 0).ticks_per_second,
        90,
        "the count holds until the next second is full"
    );
}

fn camera() -> Camera {
    Camera::follow(fixed::WorldPos::default(), 10., 16. / 9.)
}

/// Plays 240 ticks of Pong from key events: player one holds W, then S. With `overlay`, every event first passes
/// through it, as in both runners, and F3 is pressed and released often; without, there is no F3 at all. Each tick
/// the overlay, when shown, draws its panel over a copy of the game's draw list.
fn play(overlay: Option<&mut DebugOverlay>) -> (Session<Pong>, usize) {
    let mut session = Session::<Pong>::new(PongConfig::default(), 3, 60).unwrap();
    let mut input = RunnerInput::new(import_legacy(&LegacyMap::default()).unwrap(), [1280, 720]);
    let mut overlay = overlay;
    let mut panels = 0;
    for tick in 0..240u32 {
        let mut events = Vec::new();
        match tick {
            10 => events.push(D::Key(KeyCode::KeyW, true)),
            100 => events.extend([D::Key(KeyCode::KeyW, false), D::Key(KeyCode::KeyS, true)]),
            200 => events.push(D::Key(KeyCode::KeyS, false)),
            _ => {}
        }
        if overlay.is_some() && tick % 7 == 3 {
            events.insert(0, D::Key(KeyCode::F3, true));
            events.push(D::Key(KeyCode::F3, false));
        }
        for event in events {
            if overlay.as_mut().is_some_and(|o| o.takes(&event)) {
                continue;
            }
            input.push_device(event);
        }
        input.begin_frame();
        let inputs = input.take_tick_inputs(&camera(), Space::World);
        session.step(&inputs);
        if let Some(o) = overlay.as_deref()
            && o.is_shown()
        {
            let mut list = DrawList::default();
            Pong::draw(session.state(), &mut list);
            let mut meter = OverlayMeter::default();
            meter.tick(1);
            meter.frame(1);
            let items = list.items().len();
            meter
                .stats(session.tick_index(), session.hash(), items)
                .draw(&mut list);
            assert!(list.items().len() > items);
            panels += 1;
        }
    }
    (session, panels)
}

#[test]
fn toggling_never_reaches_the_hash_the_inputs_or_the_replay() {
    let (plain, none) = play(None);
    let mut overlay = DebugOverlay::new(false, true);
    let (shown, panels) = play(Some(&mut overlay));
    assert_eq!(none, 0);
    assert!(panels > 50, "the panel was drawn on many ticks ({panels})");
    assert_eq!(shown.hash(), plain.hash());
    assert_eq!(shown.record(), plain.record());
    assert_eq!(shown.tick_index(), 240);
    let moved = plain
        .record()
        .inputs
        .iter()
        .any(|i| i.players[0].axis[1] != 0);
    assert!(moved, "the run's own keys were recorded");
}
