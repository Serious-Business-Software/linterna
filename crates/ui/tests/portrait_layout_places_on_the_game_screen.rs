//! E5 rule 12: with `UiEnv::screen` set to `PORTRAIT`, layout places on 720 by 1280. Nine anchors on the screen and
//! on the safe frame, world points through the camera, the tooltip kept inside the safe area, the modal scrim over
//! the whole screen, pointers on the screen anywhere in it, and touch areas of 100 cut from their neighbours; a
//! `LANDSCAPE` env lays out and draws exactly as the headless one.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::widget::{Anchor, Place, Size, TextRef, UiTree};
use game::{DrawItem, DrawList, Inputs, Screen, View, WidgetId};
use ui::{
    Insets, Layout, Resolver, Strings, Theme, TouchPhase, UiEnv, UiPointer, UiRect, UiTouch,
    UiView, draw, layout,
};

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

/// A phone's insets in virtual pixels: status bar and home indicator.
const PHONE: Insets = Insets {
    top: 48,
    right: 0,
    bottom: 28,
    left: 0,
};
const PANEL: WidgetId = WidgetId::of("panel", 0);

fn portrait(safe: Insets) -> UiEnv {
    UiEnv {
        safe_area: safe,
        screen: Screen::PORTRAIT,
        ..UiEnv::headless()
    }
}

fn laid(tree: &UiTree, env: &UiEnv, camera: Option<&View>) -> Layout {
    let strings = Strings::new(None, &env.locale);
    let (out, warnings) = layout(
        tree,
        &Theme::default(),
        env,
        &strings,
        &UiView::new(),
        camera,
    );
    assert_eq!(warnings, []);
    out
}

fn panel_at(place: Place, env: &UiEnv, camera: Option<&View>) -> [i32; 4] {
    let mut tree = UiTree::default();
    tree.screen(PANEL, place, |n| {
        n.spacer().width(Size::Px(101)).height(Size::Px(41));
    });
    laid(&tree, env, camera).rect(PANEL).unwrap().to_px()
}

fn corner(frame: [i32; 4], anchor: Anchor) -> [i32; 2] {
    let i = ANCHORS.iter().position(|&a| a == anchor).unwrap() as i32;
    let along = |len: i32, part: i32, size: i32| match part {
        0 => 0,
        1 => len / 2 - size / 2,
        _ => len - size,
    };
    [
        frame[0] + along(frame[2], i % 3, 101),
        frame[1] + along(frame[3], i / 3, 41),
    ]
}

#[test]
fn nine_anchors_on_the_portrait_screen_and_safe_frame() {
    for (insets, safe) in [
        (Insets::default(), [0, 0, 720, 1280]),
        (PHONE, [0, 48, 720, 1204]),
    ] {
        let env = portrait(insets);
        for anchor in ANCHORS {
            let [x, y] = corner(safe, anchor);
            assert_eq!(
                panel_at(Place::safe(anchor).offset(3, -2), &env, None),
                [x + 3, y - 2, 101, 41]
            );
            let [x, y] = corner([0, 0, 720, 1280], anchor);
            assert_eq!(
                panel_at(Place::screen(anchor), &env, None),
                [x, y, 101, 41],
                "{anchor:?}"
            );
        }
    }
    let env = portrait(Insets::default());
    assert_eq!(
        panel_at(Place::screen(Anchor::BottomRight), &env, None),
        [619, 1239, 101, 41]
    );
}

#[test]
fn world_points_project_onto_the_portrait_screen() {
    let cam = View {
        center: WorldPos::default(),
        half_height: Fx::from_int(8),
    };
    let env = portrait(Insets::default());
    // 640 virtual pixels per 8 units: (2, 2) lands at (360 + 160, 640 - 160).
    let unit = WorldPos::from_units(Fx::from_int(2), Fx::from_int(2));
    assert_eq!(
        panel_at(Place::world(unit, Anchor::TopLeft), &env, Some(&cam)),
        [520, 480, 101, 41]
    );
    // Far off the right edge it moves the least distance into the safe area.
    let far = WorldPos::from_units(Fx::from_int(40), Fx::ZERO);
    let env = portrait(PHONE);
    assert_eq!(
        panel_at(Place::world(far, Anchor::Center), &env, Some(&cam)),
        [619, 620, 101, 41]
    );
}

const A: WidgetId = WidgetId::of("touch.a", 0);
const B: WidgetId = WidgetId::of("touch.b", 0);

/// Two 32 square slots 4 apart near the bottom right of the screen, the second with a tooltip.
fn slots() -> UiTree {
    let mut tree = UiTree::default();
    tree.screen(
        WidgetId::of("touch", 0),
        Place::screen(Anchor::BottomRight).offset(-4, -4),
        |n| {
            n.row(|n| {
                n.slot(A, None, 0).width(Size::Px(32)).height(Size::Px(32));
                n.slot(B, None, 0)
                    .width(Size::Px(32))
                    .height(Size::Px(32))
                    .tooltip(TextRef::Raw("A long tooltip".into()));
            })
            .gap(4);
        },
    );
    tree
}

fn at([x, y]: [i32; 2]) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

#[test]
fn touch_areas_grow_to_the_screens_target() {
    let env = portrait(Insets::default());
    let out = laid(&slots(), &env, None);
    assert_eq!(out.rect(A), Some(UiRect::px(648, 1244, 32, 32)));
    assert_eq!(out.rect(B), Some(UiRect::px(684, 1244, 32, 32)));
    let area = |p: [i32; 2]| out.hit(at(p), true).unwrap().touch_rect;
    // Grown to 100 about the centre, then cut at the neighbour's edge.
    assert_eq!(area([664, 1260]), UiRect::px(614, 1210, 70, 100));
    assert_eq!(area([700, 1260]), UiRect::px(680, 1210, 70, 100));
    assert_eq!(Screen::PORTRAIT.touch_target, 100);
}

fn press(tree: &UiTree, out: &Layout, env: &UiEnv, view: &mut UiView, p: [i32; 2], ticks: u32) {
    let mut resolver = Resolver::new();
    for tick in 0..ticks {
        let phase = if tick == 0 {
            TouchPhase::Start
        } else {
            TouchPhase::Move
        };
        let touches = if tick == 0 {
            vec![UiTouch {
                id: 1,
                phase,
                pos: at(p),
            }]
        } else {
            vec![]
        };
        let pointer = UiPointer {
            pos: None,
            buttons: 0,
            wheel: 0,
        };
        let mut inputs = Inputs::default();
        resolver.resolve(tree, out, env, view, pointer, &touches, &[], &mut inputs);
    }
}

fn bounds(item: &DrawItem) -> Option<(i8, [i32; 4])> {
    match item {
        DrawItem::Fill {
            center,
            half,
            layer,
            ..
        } => {
            let c = WorldPos::default().delta_to(*center);
            let (cx, cy) = (c.x.raw() >> 16, c.y.raw() >> 16);
            let (hx, hy) = (half.x.raw() >> 16, half.y.raw() >> 16);
            Some((*layer, [cx - hx, cy - hy, cx + hx, cy + hy]))
        }
        _ => None,
    }
}

#[test]
fn a_tooltip_low_on_the_screen_stays_in_the_safe_area() {
    let env = portrait(PHONE);
    let tree = slots();
    let out = laid(&tree, &env, None);
    let mut view = UiView::new();
    let [x, y, w, h] = out.rect(B).unwrap().to_px();
    press(&tree, &out, &env, &mut view, [x + w / 2, y + h / 2], 19);
    assert_eq!(
        view.tooltip(),
        Some(B),
        "a touch held below the old 720 rows shows the tooltip"
    );
    let strings = Strings::new(None, &env.locale);
    let mut list = DrawList::default();
    draw(
        &tree,
        &out,
        &Theme::default(),
        &env,
        &strings,
        &view,
        &mut list,
    );
    let tips: Vec<_> = list
        .items()
        .iter()
        .filter_map(|(_, _, i)| bounds(i))
        .filter(|(l, _)| *l == ui::TOOLTIP_LAYER)
        .collect();
    assert!(!tips.is_empty());
    for (_, [l, t, r, b]) in tips {
        assert!(
            l >= 0 && r <= 720 && t >= 48 && b <= 1280 - 28,
            "{:?}",
            [l, t, r, b]
        );
    }
}

#[test]
fn the_scrim_covers_the_portrait_screen() {
    let env = portrait(Insets::default());
    let mut tree = UiTree::default();
    tree.modal(
        WidgetId::of("dialog", 0),
        Place::screen(Anchor::Center),
        |n| {
            n.spacer().width(Size::Px(200)).height(Size::Px(100));
        },
    );
    let out = laid(&tree, &env, None);
    let strings = Strings::new(None, &env.locale);
    let mut list = DrawList::default();
    draw(
        &tree,
        &out,
        &Theme::default(),
        &env,
        &strings,
        &UiView::new(),
        &mut list,
    );
    let scrim: Vec<_> = list
        .items()
        .iter()
        .filter_map(|(_, _, i)| bounds(i))
        .filter(|(l, _)| *l == ui::SCRIM_LAYER)
        .collect();
    assert_eq!(scrim, [(ui::SCRIM_LAYER, [0, 0, 720, 1280])]);
}

#[test]
fn a_landscape_env_lays_out_and_draws_as_the_headless_one() {
    let base = UiEnv::headless();
    assert_eq!(base.screen, Screen::LANDSCAPE);
    let set = UiEnv {
        screen: Screen::LANDSCAPE,
        ..UiEnv::headless()
    };
    let tree = slots();
    let (a, b) = (laid(&tree, &base, None), laid(&tree, &set, None));
    assert_eq!(a, b);
    let strings = Strings::new(None, &base.locale);
    let (mut la, mut lb) = (DrawList::default(), DrawList::default());
    draw(
        &tree,
        &a,
        &Theme::default(),
        &base,
        &strings,
        &UiView::new(),
        &mut la,
    );
    draw(
        &tree,
        &b,
        &Theme::default(),
        &set,
        &strings,
        &UiView::new(),
        &mut lb,
    );
    assert_eq!(la, lb);
}
