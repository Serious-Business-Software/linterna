//! A game asks for a named tap through its tick's events (PH-10), so it never touches state, and a tick plays only the
//! last one it asked for.

use game::haptics::{HAPTIC, Haptic, Rumble};
use game::{Event, TickCtx};

const ALL: [Haptic; 9] = [
    Haptic::Select,
    Haptic::Light,
    Haptic::Medium,
    Haptic::Heavy,
    Haptic::Soft,
    Haptic::Rigid,
    Haptic::Success,
    Haptic::Warning,
    Haptic::Failure,
];

#[test]
fn every_haptic_is_an_event_that_reads_back() {
    for haptic in ALL {
        let mut ctx = TickCtx::new(1, 0);
        ctx.haptic(haptic);
        let event = &ctx.events()[0];
        assert_eq!(event.kind, HAPTIC);
        assert_eq!(Haptic::from_event(event), Some(haptic));
        assert_eq!(Rumble::from_event(event), None);
    }
}

#[test]
fn a_tick_plays_the_last_one_it_asked_for() {
    let mut ctx = TickCtx::new(1, 0);
    assert_eq!(Haptic::of_tick(ctx.events()), None);
    ctx.haptic(Haptic::Light);
    ctx.haptic(Haptic::Failure);
    ctx.rumble(0, Rumble::new(60, 120));
    ctx.emit("jump", 0, 0);
    assert_eq!(Haptic::of_tick(ctx.events()), Some(Haptic::Failure));
}

#[test]
fn an_event_that_names_no_haptic_is_none() {
    for value in [-1, 9, i32::MIN, i32::MAX] {
        let event = Event {
            kind: HAPTIC,
            id: 0,
            value,
        };
        assert_eq!(Haptic::from_event(&event), None, "{value}");
    }
}

#[test]
fn each_is_a_short_rumble_for_a_pad() {
    for haptic in ALL {
        let rumble = haptic.rumble();
        assert!((1..=100).contains(&rumble.strength()), "{haptic:?}");
        assert!((1..=200).contains(&rumble.duration_ms()), "{haptic:?}");
    }
    let strength = |haptic: Haptic| haptic.rumble().strength();
    assert!(strength(Haptic::Light) < strength(Haptic::Medium));
    assert!(strength(Haptic::Medium) < strength(Haptic::Heavy));
}
