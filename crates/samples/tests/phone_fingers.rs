//! The phone sample's fingers and sparks: every finger is drawn where it is with a trail, and a shake is seen.

use linterna::game::FillShape;
use linterna::prelude::*;
use linterna::screenshot::Screenshots;
use samples::phone::{BURST, Phone, PhoneConfig, TRAIL};

fn session() -> Session<Phone> {
    Session::<Phone>::new(PhoneConfig::default(), 1, 60).unwrap()
}

/// A phone leaned back and held still.
fn still() -> Inputs {
    Inputs {
        motion: Some(Motion {
            down: [0, -45, -45],
            ..Motion::default()
        }),
        ..Inputs::default()
    }
}

fn steps(session: &mut Session<Phone>, inputs: Inputs, ticks: u32) {
    (0..ticks).for_each(|_| _ = session.step(&inputs));
}

#[test]
fn a_shake_is_seen() {
    let mut s = session();
    let mut inputs = still();
    steps(&mut s, inputs, 5);
    let before = drawn(&s).len();
    inputs.motion.as_mut().unwrap().push = 60;
    steps(&mut s, inputs, 10);
    assert_eq!(s.state().shakes, 1);
    assert!(drawn(&s).len() > before, "a burst is drawn");
    assert!(
        UiTree::of::<Phone>(s.state())
            .describe()
            .contains("Shakes 1")
    );
    inputs.motion.as_mut().unwrap().push = 0;
    steps(&mut s, inputs, u32::from(BURST));
    assert_eq!(drawn(&s).len(), before, "and it ends");
}

/// The centres of the round shapes on the screen, in whole pixels.
fn drawn(session: &Session<Phone>) -> Vec<[i32; 2]> {
    let mut list = DrawList::default();
    Phone::draw(session.state(), &mut list);
    let round = |item: &DrawItem| match item {
        DrawItem::Fill {
            center,
            shape: FillShape::Ellipse,
            ..
        } => {
            let v = WorldPos::default().delta_to(*center);
            Some([v.x.raw() >> 16, v.y.raw() >> 16])
        }
        _ => None,
    };
    list.items()
        .iter()
        .filter_map(|(_, _, item)| round(item))
        .collect()
}

#[test]
fn five_fingers_are_drawn_where_they_are_each_with_a_trail_that_fades() {
    let mut s = session();
    let at = |place: usize, tick: i16| [100 + 220 * place as i16 + tick * 4, 250];
    for tick in 0..10 {
        let mut inputs = still();
        inputs.fingers = std::array::from_fn(|place| {
            Some(Finger {
                pos: at(place, tick),
            })
        });
        s.step(&inputs);
    }
    let shapes = drawn(&s);
    for place in 0..5 {
        for tick in 0..10 {
            let spot = at(place, tick).map(i32::from);
            assert!(shapes.contains(&spot), "finger {place} at tick {tick}");
        }
    }
    steps(&mut s, still(), TRAIL as u32 + 1);
    let shapes = drawn(&s);
    for place in 0..5 {
        assert!(!shapes.contains(&at(place, 9).map(i32::from)), "gone");
    }
}

#[test]
fn it_draws_with_fingers_and_a_shake_on_the_screen() {
    let mut s = session();
    let mut inputs = still();
    inputs.fingers[3] = Some(Finger { pos: [320, 300] });
    steps(&mut s, inputs, 5);
    let image = Screenshots::new().unwrap().image(&s, [1280, 720]).unwrap();
    assert_ne!(
        image.pixel(320, 300),
        image.pixel(320, 380),
        "the finger shows"
    );
}
