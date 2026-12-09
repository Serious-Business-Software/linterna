//! A target with `List` content (render contract, Fixed rule 7) draws its own list: world items through the target's
//! view, moved between the previous plan's list and the current one, and screen items one unit per target pixel
//! from the top left. The target is 160 by 90 pixels at ten pixels a unit, drawn 1:1 over output pixels 80 to 240 by
//! 45 to 135.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::render::{CameraDesc, CameraId, RenderPlan, TargetDesc, TargetId};
use game::{Color, DrawItem, DrawList, Rgba, Space, View};
use render::capture::Capturer;
use render::compose::GameFrame;

const THIRD: Fx = Fx(21627);

fn view(half_height: Fx) -> View {
    View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height,
    }
}

/// A plan whose target 1 lists a red square at `x` units (plus a third) and a blue screen square over target
/// pixels 0 to 20.
fn plan(x: i32) -> RenderPlan {
    let mut plan = RenderPlan::default();
    plan.camera(
        CameraId(0),
        CameraDesc::new(view(Fx::from_int(9))).layers(5..=5),
    );
    let desc = TargetDesc::new([160, 90], view(Fx(9 * 32768)))
        .list()
        .clear(Rgba::rgb(10, 10, 12));
    let list = plan.target(TargetId(1), desc);
    let square = DrawItem::Rect {
        center: WorldPos::from_units(Fx::from_int(x) + THIRD, THIRD),
        half: Vec2Fx::new(Fx::ONE, Fx::ONE),
        color: Color::Red,
    };
    list.push(1, false, square);
    let corner = DrawItem::Rect {
        center: WorldPos::from_units(Fx::from_int(10), Fx::from_int(10)),
        half: Vec2Fx::new(Fx::from_int(10), Fx::from_int(10)),
        color: Color::Blue,
    };
    list.push_in(Space::Screen, 2, false, corner);
    plan
}

fn scene() -> DrawList {
    let mut list = DrawList::default();
    let item = DrawItem::Target {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half: Vec2Fx::new(Fx::from_int(8), Fx(9 * 32768)),
        target: TargetId(1),
        source: None,
        angle: Angle::ZERO,
        flip_x: false,
        flip_y: false,
        tint: Rgba::rgb(255, 255, 255),
        layer: 5,
    };
    list.push(9, false, item);
    list
}

fn rgba(c: Color) -> [u8; 4] {
    let [r, g, b] = c.srgb();
    [r, g, b, 255]
}

#[test]
fn a_list_target_draws_its_own_interpolated_list() {
    let mut capturer = Capturer::new().expect("gpu");
    let (list, prev_plan, plan) = (scene(), plan(-2), plan(2));
    let frame = GameFrame {
        prev_plan: &prev_plan,
        alpha: 0.5,
        ..GameFrame::still(
            &list,
            &plan,
            view(Fx::from_int(9)),
            Some(Color::Black),
            255,
            2,
            60,
        )
    };
    let (image, report) = capturer.capture_frame(&frame, [320, 180]).unwrap();
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    // Halfway from -2 to 2 units the square is centred a third of a unit right of the middle, at about x 163.
    assert_eq!(image.pixel(163, 90), rgba(Color::Red));
    for x in [143, 183] {
        assert_eq!(image.pixel(x, 90), rgba(Color::Black), "x {x}");
    }
    assert_eq!(image.pixel(85, 50), rgba(Color::Blue));
    assert_eq!(image.pixel(98, 63), rgba(Color::Blue));
    for (x, y) in [(102, 50), (85, 67)] {
        assert_eq!(image.pixel(x, y), rgba(Color::Black), "{x},{y}");
    }
}
