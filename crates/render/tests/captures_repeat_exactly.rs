//! Render contract conformance test 16: two captures of one state, and captures after the target pool reuses its
//! textures, are identical, and targets keep nothing between frames.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::render::{CameraDesc, CameraId, RenderPlan, TargetDesc, TargetId};
use game::{Color, DrawItem, DrawList, Rgba, View};
use render::capture::Capturer;
use render::compose::GameFrame;
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [320, 180];

fn at(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x) + Fx(21627), Fx::from_int(y) + Fx(21627))
}

fn view() -> View {
    View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: Fx::from_int(9),
    }
}

fn target_item(id: u16, x: i32) -> DrawItem {
    DrawItem::Target {
        center: WorldPos::from_units(Fx::from_int(x), Fx::ZERO),
        half: Vec2Fx::new(Fx::from_int(4), Fx::from_int(4)),
        target: TargetId(id),
        source: None,
        angle: Angle::ZERO,
        flip_x: false,
        flip_y: false,
        tint: Rgba::rgb(255, 255, 255),
        layer: 5,
    }
}

/// Two targets of one size on the same view, drawn side by side; with `content` a red square sits on layer 0.
fn list(content: bool) -> DrawList {
    let mut list = DrawList::default();
    if content {
        let square = DrawItem::Rect {
            center: at(0, 0),
            half: Vec2Fx::new(Fx::from_int(2), Fx::from_int(2)),
            color: Color::Red,
        };
        list.push(1, false, square);
    }
    list.push(2, false, target_item(1, -6));
    list.push(3, false, target_item(2, 6));
    list
}

fn plan() -> RenderPlan {
    let mut plan = RenderPlan::default();
    plan.camera(CameraId(0), CameraDesc::new(view()).layers(5..=5));
    for id in [1, 2] {
        let desc = TargetDesc::new([80, 80], view())
            .layers(0..=0)
            .clear(Rgba::rgb(0, 0, 255));
        plan.target(TargetId(id), desc);
    }
    plan
}

fn capture(capturer: &mut Capturer, list: &DrawList, plan: &RenderPlan) -> RgbaImage {
    let frame = GameFrame::still(list, plan, view(), Some(Color::Black), 255, 3, 60);
    let (image, report) = capturer.capture_frame(&frame, SIZE).unwrap();
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    image
}

#[test]
fn captures_repeat_exactly() {
    let mut capturer = Capturer::new().expect("gpu");
    let (full, empty, plan) = (list(true), list(false), plan());
    let first = capture(&mut capturer, &full, &plan);
    // Each target shows the red square at its centre over its blue clear colour.
    for x in [100, 220] {
        let [r, g, b] = Color::Red.srgb();
        assert_eq!(first.pixel(x, 90), [r, g, b, 255], "red at {x}");
        assert_eq!(first.pixel(x - 35, 90), [0, 0, 255, 255], "blue at {x}");
    }
    assert_eq!(capture(&mut capturer, &full, &plan), first);

    // Without the square the same pool textures show only their clear colour.
    let cleared = capture(&mut capturer, &empty, &plan);
    for x in [100, 220] {
        assert_eq!(
            cleared.pixel(x, 90),
            [0, 0, 255, 255],
            "nothing kept at {x}"
        );
    }
    let mut fresh = Capturer::new().expect("gpu");
    assert_eq!(capture(&mut fresh, &empty, &plan), cleared);
    assert_eq!(capture(&mut capturer, &full, &plan), first);
}
