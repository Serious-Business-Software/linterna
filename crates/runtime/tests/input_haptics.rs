//! Where a tick's rumbles and haptics go (PH-10): to a pad, or to the phone when player one's pad does not take them,
//! never to both.

use game::haptics::{Haptic, Rumble};
use game::{Event, TickCtx};
use runtime::input::{self, PhoneHaptic, RumbleError, play_haptics};

fn asked(f: impl FnOnce(&mut TickCtx)) -> Vec<Event> {
    let mut ctx = TickCtx::new(1, 0);
    f(&mut ctx);
    ctx.events().to_vec()
}

type Played = (Vec<(usize, input::Rumble)>, Vec<PhoneHaptic>);

/// Plays `events` with a pad for each of `pads`.
fn played(events: &[Event], pads: &[usize]) -> Played {
    let (mut on_pads, mut on_phone) = (Vec::new(), Vec::new());
    play_haptics(
        events,
        |player, effect| {
            if !pads.contains(&player) {
                return Err(RumbleError::Disconnected);
            }
            on_pads.push((player, effect));
            Ok(())
        },
        |haptic| on_phone.push(haptic),
    );
    (on_pads, on_phone)
}

#[test]
fn a_haptic_goes_to_the_phone_when_there_is_no_pad() {
    let events = asked(|ctx| ctx.haptic(Haptic::Success));
    let want = (vec![], vec![PhoneHaptic::Haptic(Haptic::Success)]);
    assert_eq!(played(&events, &[]), want);
    assert_eq!(played(&events, &[1]), want, "that pad is another player's");
}

#[test]
fn a_pad_gets_a_short_rumble_instead_of_the_phone() {
    let events = asked(|ctx| ctx.haptic(Haptic::Heavy));
    let (on_pads, on_phone) = played(&events, &[0]);
    let rumble = Haptic::Heavy.rumble();
    let effect = input::Rumble {
        low: u16::MAX,
        high: u16::MAX,
        duration_ms: rumble.duration_ms(),
    };
    assert_eq!(rumble.strength(), 100);
    assert_eq!((on_pads, on_phone), (vec![(0, effect)], vec![]));
}

#[test]
fn only_the_last_haptic_of_a_tick_plays() {
    let events = asked(|ctx| {
        ctx.haptic(Haptic::Light);
        ctx.haptic(Haptic::Warning);
    });
    let want = vec![PhoneHaptic::Haptic(Haptic::Warning)];
    assert_eq!(played(&events, &[]).1, want);
    assert_eq!(played(&events, &[0]).0.len(), 1);
}

#[test]
fn rumbles_go_where_they_went_before() {
    let events = asked(|ctx| {
        ctx.rumble(0, Rumble::new(50, 80));
        ctx.rumble(1, Rumble::new(100, 40));
    });
    let half = u16::MAX / 2;
    let effect = |level, duration_ms| input::Rumble {
        low: level,
        high: level,
        duration_ms,
    };
    let want = vec![(0, effect(half, 80)), (1, effect(u16::MAX, 40))];
    assert_eq!(played(&events, &[0, 1]), (want, vec![]));
    let phone = vec![PhoneHaptic::Rumble(Rumble::new(50, 80))];
    assert_eq!(played(&events, &[]), (vec![], phone), "player one's only");
}
