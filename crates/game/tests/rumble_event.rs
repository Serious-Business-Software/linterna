//! A game asks for a rumble through its tick's events (F-160): the runner sends it to the player's pad, or on a
//! phone with no pad to the phone's haptics. It is an event like any other, so it never touches state.

use game::TickCtx;
use game::haptics::{RUMBLE, Rumble};

#[test]
fn a_rumble_is_an_event_that_reads_back() {
    let mut ctx = TickCtx::new(1, 0);
    ctx.emit("jump", 0, 0);
    ctx.rumble(1, Rumble::new(60, 120));
    let events = ctx.events();
    assert_eq!(events[1].kind, RUMBLE);
    assert_eq!(
        Rumble::from_event(&events[1]),
        Some((1, Rumble::new(60, 120)))
    );
    assert_eq!(Rumble::from_event(&events[0]), None);
}

#[test]
fn strength_is_a_percentage() {
    let r = Rumble::new(250, 40);
    assert_eq!((r.strength(), r.duration_ms()), (100, 40));
    let mut ctx = TickCtx::new(1, 0);
    ctx.rumble(0, Rumble::new(0, u16::MAX));
    assert_eq!(
        Rumble::from_event(&ctx.events()[0]),
        Some((0, Rumble::new(0, u16::MAX)))
    );
}
