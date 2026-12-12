//! E5 rule 13: on a portrait screen the toast centres on 720, captions sit above the bottom of 1280 inside the safe
//! insets, and the touch pad rests at (180, 1120), puts Action at (600, 1160) and Start at (360, 40), with its Start
//! zone and stick half measured from 360. For the landscape screen every overlay draws exactly as the old functions.

use fixed::WorldPos;
use game::progress::Achievement;
use game::{DrawItem, DrawList, Screen, ScreenSetup};
use runtime::captions;
use runtime::input::{DeviceEvent, KeyCode, TouchPad, TouchPhase};
use runtime::toast::Toasts;
use ui::{Insets, TextScale};

static WIN: Achievement = Achievement::new("first-win", "First win", "Win a match.");

fn portrait() -> ScreenSetup {
    ScreenSetup {
        screen: Screen::PORTRAIT,
        insets: [0; 4],
        phone: false,
    }
}

fn xy(p: &WorldPos) -> [i32; 2] {
    let d = WorldPos::default().delta_to(*p);
    [d.x.raw() >> 16, d.y.raw() >> 16]
}

/// Each fill's left, top, right and bottom edges, and each circle's centre.
fn shapes(list: &DrawList) -> (Vec<[i32; 4]>, Vec<[i32; 2]>) {
    let (mut fills, mut circles) = (Vec::new(), Vec::new());
    for (_, _, item) in list.items() {
        match item {
            DrawItem::Fill { center, half, .. } => {
                let [x, y] = xy(center);
                let [hx, hy] = [half.x.raw() >> 16, half.y.raw() >> 16];
                fills.push([x - hx, y - hy, x + hx, y + hy]);
            }
            DrawItem::Circle { center, .. } => circles.push(xy(center)),
            _ => {}
        }
    }
    (fills, circles)
}

#[test]
fn the_toast_centres_on_the_portrait_screen() {
    let mut toasts = Toasts::default();
    toasts.push(&WIN);
    let mut out = DrawList::default();
    toasts.draw_on(&mut out, Screen::PORTRAIT.size);
    let (fills, _) = shapes(&out);
    let [l, _, r, _] = fills[0];
    assert!((l + r - 720).abs() <= 1, "centred on 720: {:?}", fills[0]);
    let (mut a, mut b) = (DrawList::default(), DrawList::default());
    toasts.draw(&mut a);
    toasts.draw_on(&mut b, Screen::LANDSCAPE.size);
    assert_eq!(a, b);
}

#[test]
fn captions_sit_at_the_bottom_of_the_portrait_screen() {
    let lines = vec!["Footsteps".to_string(), "A door creaks open".to_string()];
    let safe = Insets {
        top: 0,
        right: 10,
        bottom: 40,
        left: 30,
    };
    let mut out = DrawList::default();
    captions::draw_on(
        &mut out,
        &lines,
        TextScale::P100,
        safe,
        Screen::PORTRAIT.size,
    );
    let (fills, _) = shapes(&out);
    assert_eq!(fills.len(), 2);
    let lowest = fills[0];
    assert!(
        lowest[3] <= 1280 - 40 - 24 && lowest[3] >= 1280 - 40 - 24 - 1,
        "{lowest:?}"
    );
    assert!(
        (lowest[0] + lowest[2] - (30 + 710)).abs() <= 1,
        "centred in the safe area: {lowest:?}"
    );
    for scale in [TextScale::P100, TextScale::P200] {
        let (mut a, mut b) = (DrawList::default(), DrawList::default());
        captions::draw(&mut a, &lines, scale, safe);
        captions::draw_on(&mut b, &lines, scale, safe, Screen::LANDSCAPE.size);
        assert_eq!(a, b);
    }
}

fn drained(pad: &mut TouchPad) -> Vec<DeviceEvent> {
    let mut out = Vec::new();
    pad.drain(&mut out);
    out
}

#[test]
fn the_touch_pad_places_its_pieces_on_the_portrait_screen() {
    // A 720 by 1280 drawable: one drawable pixel per virtual pixel.
    let mut pad = TouchPad::new([720, 1280]);
    pad.set_screen(portrait());
    pad.show();
    let mut out = DrawList::default();
    pad.draw(&mut out);
    let (_, circles) = shapes(&out);
    assert_eq!(circles, [[180, 1120], [180, 1120], [600, 1160], [360, 40]]);
    // Start at the top middle, Action right of 360, the stick left of it.
    pad.contact(1, TouchPhase::Start, [400., 60.]);
    assert_eq!(
        drained(&mut pad),
        vec![DeviceEvent::Key(KeyCode::Space, true)]
    );
    pad.contact(1, TouchPhase::End, [400., 60.]);
    drained(&mut pad);
    pad.contact(2, TouchPhase::Start, [500., 900.]);
    assert_eq!(
        drained(&mut pad),
        vec![DeviceEvent::Key(KeyCode::KeyJ, true)]
    );
    pad.contact(2, TouchPhase::End, [500., 900.]);
    drained(&mut pad);
    pad.contact(3, TouchPhase::Start, [300., 900.]);
    pad.contact(3, TouchPhase::Move, [360., 900.]);
    assert_eq!(
        drained(&mut pad),
        vec![DeviceEvent::Key(KeyCode::KeyD, true)],
        "x 300 is the stick's half"
    );
}

#[test]
fn the_landscape_touch_pad_is_unchanged() {
    let draw = |set: bool| {
        let mut pad = TouchPad::new([1280, 720]);
        if set {
            pad.set_screen(ScreenSetup::default());
        }
        pad.show();
        pad.contact(1, TouchPhase::Start, [200., 500.]);
        pad.contact(1, TouchPhase::Move, [300., 450.]);
        pad.contact(2, TouchPhase::Start, [1100., 600.]);
        let mut out = DrawList::default();
        pad.draw(&mut out);
        (out, drained(&mut pad))
    };
    assert_eq!(draw(false), draw(true));
    let (out, _) = draw(false);
    let (_, circles) = shapes(&out);
    assert_eq!(circles[2], [1160, 600]);
    assert_eq!(circles[3], [640, 40]);
}
