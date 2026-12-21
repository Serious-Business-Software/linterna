//! The canvas renderer (platform ports contract, PP-3) beside the GPU's: clips, whole-pixel screen items, blend
//! modes, split screens, camera clears, fixed resolutions and the portrait screen.

mod support;

use fixed::Fx;
use game::render::{CameraDesc, CameraId, HudResolution, RenderPlan, Resolution, Scale, Viewport};
use game::{
    BlendMode, ClipRect, Color, DrawItem, DrawList, FillShape, Rgba, Screen, ScreenSetup, Space,
};
use support::{SPLIT, at, both, list, plain, v, view};

const TEAL: Rgba = Rgba::new(20, 180, 160, 140);

#[test]
fn clips_snapping_and_blend_modes() {
    let bar = |x, y, color| DrawItem::Fill {
        center: at(x, y),
        half: v(101, 33),
        shape: FillShape::Rect,
        color,
        layer: 0,
    };
    let mut l = list(Space::World, vec![bar(-20, 10, Rgba::rgb(120, 60, 30))]);
    let modes = [BlendMode::Add, BlendMode::Multiply, BlendMode::Screen];
    for (i, mode) in modes.into_iter().enumerate() {
        let id = 20 + i as u32;
        l.push_blended(
            Space::World,
            id,
            false,
            bar(-60 + 40 * i as i32, 40 - 30 * i as i32, TEAL),
            mode,
        );
    }
    l.push_clipped(
        30,
        true,
        bar(301, 201, Rgba::rgb(250, 250, 250)),
        ClipRect::new(230, 190, 91, 300),
    );
    let d = plain(&l);
    assert!(d.max <= 3, "{d:?}");
}

/// A world and a HUD to look at through cameras.
fn scene() -> DrawList {
    let mut l = list(
        Space::World,
        vec![
            DrawItem::Sprite {
                center: at(-60, 20),
                half: v(24, 24),
                sprite: SPLIT,
                frame: 0,
                flip_x: false,
                tint: Color::White,
                layer: 0,
            },
            DrawItem::Rect {
                center: at(50, -20),
                half: v(30, 20),
                color: Color::Orange,
            },
        ],
    );
    let hud = DrawItem::Fill {
        center: at(200, 100),
        half: v(80, 40),
        shape: FillShape::Rect,
        color: TEAL,
        layer: 5,
    };
    l.push_in(Space::Screen, 40, true, hud);
    l
}

#[test]
fn split_screens_match_exactly() {
    let mut split = RenderPlan::default();
    let half = |x| Viewport::new(Fx::ratio(x, 2), Fx::ZERO, Fx::ratio(1, 2), Fx::ONE);
    split.camera(CameraId(1), CameraDesc::new(view()).viewport(half(0)));
    let right = CameraDesc::new(view()).viewport(half(1));
    split.camera(CameraId(2), right.clear(Rgba::new(200, 40, 40, 128)));
    let d = both(&scene(), &split, ScreenSetup::default());
    assert!(d.max <= 1, "{d:?}");
}

#[test]
fn the_portrait_screen_matches_exactly() {
    let screen = Screen::PORTRAIT;
    let portrait = ScreenSetup {
        screen,
        ..ScreenSetup::default()
    };
    let d = both(&scene(), &RenderPlan::default(), portrait);
    assert!(d.max <= 1, "{d:?}");
}

/// A fixed resolution is enlarged by drawing at the screen's own, so edges fall inside its big pixels.
#[test]
fn a_fixed_resolution_lands_in_the_same_place() {
    for hud in [HudResolution::Native, HudResolution::Fixed] {
        let mut small = RenderPlan::default();
        let (size, scale) = ([200, 110], Scale::Integer);
        small.resolution(Resolution::Fixed { size, scale, hud });
        let d = both(&scene(), &small, ScreenSetup::default());
        assert!(d.within_4 >= 0.997, "{hud:?} {d:?}");
    }
}
