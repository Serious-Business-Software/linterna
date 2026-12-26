//! The phone speed test plays by itself, the same way every time, and draws in each section what the section says.

use linterna::d3::{DrawItem3d, Tonemap3d};
use linterna::game::render::Resolution;
use linterna::game::speed_test::{DONE, SECTION};
use linterna::prelude::*;
use phone_speed::{NAMES, PhoneSpeed, SECTIONS, length, section_at};

fn session() -> Session<PhoneSpeed> {
    Session::from_json(serde_json::json!({}), 1, 60).expect("the test starts")
}

#[test]
fn it_goes_through_every_section_and_ends_in_under_three_minutes() {
    let mut session = session();
    let mut seen = Vec::new();
    for _ in 0..length() + 120 {
        session.step(&Inputs::default());
        let tick = session.tick_index();
        seen.extend(session.events().iter().map(|e| (e.kind, e.id, tick)));
    }
    let (last, sections) = seen.split_last().expect("events");
    assert_eq!((last.0, last.2), (DONE, length() + 1));
    let ids: Vec<u32> = sections.iter().map(|s| s.1).collect();
    assert!(sections.iter().all(|s| s.0 == SECTION));
    assert_eq!(ids, (0..NAMES.len() as u32).collect::<Vec<_>>());
    assert!(length() < 180 * 60);
}

/// Section `name`'s 3D list and render plan, one tick into it.
fn drawn(name: &str) -> (DrawList3d, RenderPlan) {
    let index = NAMES.iter().position(|&n| n == name).expect("a section");
    let start = SECTIONS[..index].iter().map(|s| s.1 * 60).sum::<u32>();
    let mut session = session();
    for _ in 0..start + 1 {
        session.step(&Inputs::default());
    }
    assert_eq!(section_at(session.state().tick), Some((index, false)));
    let (mut list, mut plan) = (DrawList3d::new(), RenderPlan::default());
    PhoneSpeed::draw_3d(session.state(), &mut list);
    PhoneSpeed::render(session.state(), &mut plan);
    (list, plan)
}

fn count(list: &DrawList3d, which: impl Fn(&DrawItem3d) -> bool) -> usize {
    list.items()
        .iter()
        .filter(|(_, _, item)| which(item))
        .count()
}

#[test]
fn each_section_changes_the_one_thing_it_names() {
    let lit = |i: &DrawItem3d| matches!(i, DrawItem3d::Light { .. });
    let shadowed = |i: &DrawItem3d| matches!(i, DrawItem3d::Light { shadows: true, .. });
    let blocks = |i: &DrawItem3d| matches!(i, DrawItem3d::Primitive { .. });
    let (court, plan) = drawn("courtyard");
    assert_eq!((count(&court, lit), count(&court, shadowed)), (4, 1));
    assert_eq!(court.environment().tonemap, Tonemap3d::Aces);
    assert_eq!(plan.resolution_mode(), Resolution::Native);
    assert_eq!(count(&drawn("no shadows").0, shadowed), 0);
    assert_eq!(count(&drawn("seven lamps").0, lit), 8);
    assert_eq!(count(&drawn("crowd").0, blocks), 600);
    assert_eq!(drawn("no glow").0.environment().tonemap, Tonemap3d::None);
    let Resolution::Fixed { size, .. } = drawn("size 50%").1.resolution_mode() else {
        panic!("half the size");
    };
    assert_eq!(size, [1311, 603]);
}

#[test]
fn two_runs_are_the_same() {
    let (mut a, mut b) = (session(), session());
    for _ in 0..700 {
        a.step(&Inputs::default());
        b.step(&Inputs::default());
    }
    assert_eq!(a.hash(), b.hash());
    let list = |s: &Session<PhoneSpeed>| {
        let mut out = DrawList3d::new();
        PhoneSpeed::draw_3d(s.state(), &mut out);
        out
    };
    assert_eq!(list(&a), list(&b));
}
