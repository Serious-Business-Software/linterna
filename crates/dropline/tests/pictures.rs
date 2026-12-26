//! The look, compared by the bytes of its pictures in every build, and what drawing it costs.

use dropline::{DropLine, SUB, tour};
use handheld::prelude::*;
use handheld::render_mono::Painter;

/// FNV-1a, to name a picture in one number.
fn name_of(bytes: &[u8]) -> u64 {
    let mix = |hash: u64, byte: &u8| (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, mix)
}

#[test]
fn the_tour_looks_the_same_everywhere() {
    let whole = tour::session().record();
    let mut session = Session::<DropLine>::from_replay(&whole, 0).unwrap();
    let mut painter = Painter::new::<DropLine>().unwrap();
    let (mut names, mut most) = (Vec::new(), [0; 3]);
    for (tick, inputs) in whole.inputs.iter().enumerate() {
        session.step(inputs);
        if tick % 10 == 0 {
            let frame = painter.draw::<DropLine>(session.state(), session.tick_index());
            if tick % 250 == 30 {
                names.push(name_of(frame.bytes()));
            }
            let work = painter.renderer().work();
            for (most, now) in most.iter_mut().zip([work.items, work.spans, work.pixels]) {
                *most = (*most).max(now);
            }
            let lacks: Vec<_> = painter.report().found().collect();
            assert!(lacks.is_empty(), "{lacks:?}");
        }
    }
    // After a change of the look on purpose: look at `dropline-tour`'s pictures, then copy the new numbers.
    let want: [u64; 6] = [
        0x6a7fe2e8e882bfd5,
        0x99aed390a83a08da,
        0xf09f96b9e720d41a,
        0x5e2f3d2f22e506d7,
        0x15a5df2994c8cb13,
        0x1001a3698b2994ac,
    ];
    assert_eq!(names, want, "{names:#x?}");
    // The title is the most: the sea fills the screen's 96,000 pixels once, and its card is four boxes in one another.
    assert!(
        most[0] < 90 && most[1] < 4_000 && most[2] < 240_000,
        "{most:?}"
    );
}

#[test]
fn the_floor_of_the_sea_is_drawn() {
    let mut session = tour::session();
    let mut state = session.state().clone();
    session.step(&Inputs::default());
    state.line = dropline::LINE[1] * SUB;
    state.fish.clear();
    let mut painter = Painter::new::<DropLine>().unwrap();
    let frame = painter.draw::<DropLine>(&state, 1);
    assert_eq!(frame.size(), [400, 240]);
    assert_eq!(name_of(frame.bytes()), 0x5cf3a2d01d7dc32d);
}
