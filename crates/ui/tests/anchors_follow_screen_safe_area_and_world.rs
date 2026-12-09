//! Conformance test 11 of the UI toolkit contract (Fixed rule 9): nine anchors on the screen and on the safe area
//! of phone and tablet fixtures; world points projected through the camera's view, floored, offset and moved the
//! least distance into the safe area.

use fixed::{Fx, WorldPos};
use game::widget::{Anchor, Place, Size, UiTree};
use game::{View, WidgetId};
use ui::{Insets, Strings, Theme, UiEnv, UiRect, UiView, layout};

const ANCHORS: [Anchor; 9] = [
    Anchor::TopLeft,
    Anchor::Top,
    Anchor::TopRight,
    Anchor::Left,
    Anchor::Center,
    Anchor::Right,
    Anchor::BottomLeft,
    Anchor::Bottom,
    Anchor::BottomRight,
];

/// A phone held sideways (notch and home indicator) and a tablet (status bar and home indicator), in virtual
/// pixels.
const PHONE: Insets = Insets {
    top: 0,
    right: 47,
    bottom: 14,
    left: 47,
};
const TABLET: Insets = Insets {
    top: 16,
    right: 0,
    bottom: 13,
    left: 0,
};

const PANEL: WidgetId = WidgetId::of("panel", 0);

/// Where a 101 by 41 panel placed at `place` lands.
fn panel_at(place: Place, safe: Insets, camera: Option<&View>) -> [i32; 4] {
    let mut tree = UiTree::default();
    tree.screen(PANEL, place, |n| {
        n.spacer().width(Size::Px(101)).height(Size::Px(41));
    });
    let env = UiEnv {
        safe_area: safe,
        ..UiEnv::headless()
    };
    let strings = Strings::new(None, &env.locale);
    let theme = Theme::default();
    let (layout, warnings) = layout(&tree, &theme, &env, &strings, &UiView::new(), camera);
    assert_eq!(warnings, []);
    layout.rect(PANEL).unwrap().to_px()
}

/// The expected top-left corner of a 101 by 41 panel at `anchor` in `frame`.
fn corner(frame: [i32; 4], anchor: Anchor) -> [i32; 2] {
    let i = ANCHORS.iter().position(|&a| a == anchor).unwrap() as i32;
    let (h, v) = (i % 3, i / 3);
    let along = |len: i32, part: i32, size: i32| match part {
        0 => 0,
        1 => len / 2 - size / 2,
        _ => len - size,
    };
    [
        frame[0] + along(frame[2], h, 101),
        frame[1] + along(frame[3], v, 41),
    ]
}

#[test]
fn nine_anchors_on_the_screen_and_each_safe_area() {
    let frames = [
        (Insets::default(), [0, 0, 1280, 720]),
        (PHONE, [47, 0, 1186, 706]),
        (TABLET, [0, 16, 1280, 691]),
    ];
    for (insets, safe) in frames {
        for anchor in ANCHORS {
            let [x, y] = corner(safe, anchor);
            let got = panel_at(Place::safe(anchor).offset(3, -2), insets, None);
            assert_eq!(got, [x + 3, y - 2, 101, 41], "safe {anchor:?} {insets:?}");
            let [x, y] = corner([0, 0, 1280, 720], anchor);
            let got = panel_at(Place::screen(anchor), insets, None);
            assert_eq!(got, [x, y, 101, 41], "screen {anchor:?} ignores {insets:?}");
        }
    }
    let top = panel_at(Place::screen(Anchor::Top), Insets::default(), None);
    assert_eq!(top, [590, 0, 101, 41], "a floored half on each side");
}

fn camera() -> View {
    View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: Fx::from_int(8),
    }
}

fn world(x: Fx, y: Fx) -> WorldPos {
    WorldPos::from_units(x, y)
}

#[test]
fn world_points_project_through_the_camera() {
    let cam = camera();
    let unit = world(Fx::from_int(4), Fx::from_int(2));
    let beside = Place::world(unit, Anchor::Left).offset(24, 0);
    assert_eq!(
        panel_at(beside, Insets::default(), Some(&cam)),
        [844, 250, 101, 41]
    );
    let above = Place::world(unit, Anchor::Bottom).offset(0, -8);
    assert_eq!(
        panel_at(above, Insets::default(), Some(&cam)),
        [770, 221, 101, 41]
    );
    let third = world(Fx(21845), Fx(-21845));
    let p = panel_at(
        Place::world(third, Anchor::TopLeft),
        Insets::default(),
        Some(&cam),
    );
    assert_eq!(
        p,
        [654, 374, 101, 41],
        "projected points floor to whole pixels"
    );
    let moved = View {
        center: world(Fx::from_int(4), Fx::ZERO),
        half_height: Fx::from_int(4),
    };
    let p = panel_at(
        Place::world(unit, Anchor::Center),
        Insets::default(),
        Some(&moved),
    );
    assert_eq!(p, [590, 160, 101, 41]);
}

#[test]
fn world_panels_move_the_least_distance_into_the_safe_area() {
    let cam = camera();
    let far =
        |x: i32, y: i32| Place::world(world(Fx::from_int(x), Fx::from_int(y)), Anchor::Center);
    assert_eq!(
        panel_at(far(100, 0), PHONE, Some(&cam)),
        [1132, 340, 101, 41]
    );
    assert_eq!(
        panel_at(far(-100, 0), PHONE, Some(&cam)),
        [47, 340, 101, 41]
    );
    assert_eq!(
        panel_at(far(0, -100), PHONE, Some(&cam)),
        [590, 665, 101, 41]
    );
    assert_eq!(
        panel_at(far(0, 100), TABLET, Some(&cam)),
        [590, 16, 101, 41]
    );
    let corner = Place::world(world(Fx::from_int(14), Fx::from_int(-8)), Anchor::TopLeft);
    assert_eq!(panel_at(corner, TABLET, Some(&cam)), [1179, 666, 101, 41]);
}

#[test]
fn without_a_camera_a_world_panel_uses_the_screen() {
    let unit = world(Fx::from_int(4), Fx::from_int(2));
    let p = panel_at(Place::world(unit, Anchor::BottomRight), PHONE, None);
    assert_eq!(p, [1179, 679, 101, 41]);
    let flat = View {
        half_height: Fx::ZERO,
        ..camera()
    };
    assert_eq!(
        panel_at(Place::world(unit, Anchor::BottomRight), PHONE, Some(&flat)),
        p
    );
    assert_eq!(UiRect::px(1, 2, 3, 4).to_px(), [1, 2, 3, 4]);
}
