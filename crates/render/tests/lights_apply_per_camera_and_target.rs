//! Render contract conformance test 21: each camera and target lights its own view at its own ambient level, by the
//! light pass's falloff: a white floor under a white light of radius `r` at full intensity is lit to
//! `ambient + (1 - (d / r)^2)^2` in linear light at distance `d`, capped at 1. Screen items are never lit.
//!
//! The output is 320 by 180. Camera 0 (left half, ambient 0) looks at the light; camera 1 (right half, ambient 255,
//! so unlit) shows target 1, which looks at the light at ambient 0 from the same size and scale, drawn 1:1; camera 2
//! (bottom right quadrant, no override) looks at bare floor at the game's ambient 100. Every view is 5 pixels a unit.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::render::{CameraDesc, CameraId, RenderPlan, TargetDesc, TargetId, Viewport};
use game::{Color, DrawItem, DrawList, Rgba, Space, View};
use render::capture::Capturer;
use render::compose::GameFrame;

const THIRD: Fx = Fx(21627);
const RADIUS: f64 = 4.0;

fn light() -> WorldPos {
    WorldPos::from_units(THIRD, THIRD)
}

fn view(center: WorldPos) -> View {
    View {
        center,
        half_height: Fx::from_int(9),
    }
}

fn far(x: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::ZERO)
}

fn scene() -> DrawList {
    let mut list = DrawList::default();
    let floor = DrawItem::Rect {
        center: far(0),
        half: Vec2Fx::new(Fx::from_int(300), Fx::from_int(300)),
        color: Color::White,
    };
    list.push(1, false, floor);
    let lamp = DrawItem::Light {
        center: light(),
        radius: Fx::from_int(RADIUS as i32),
        color: Color::White,
        intensity: 255,
    };
    list.push(2, false, lamp);
    let mirror = DrawItem::Target {
        center: far(100),
        half: Vec2Fx::new(Fx::from_int(16), Fx::from_int(18)),
        target: TargetId(1),
        source: None,
        angle: Angle::ZERO,
        flip_x: false,
        flip_y: false,
        tint: Rgba::rgb(255, 255, 255),
        layer: 5,
    };
    list.push(3, false, mirror);
    // A white screen bar over output pixels 10 to 30 by 10 to 30, in camera 0's dark corner.
    let bar = DrawItem::Rect {
        center: WorldPos::from_units(Fx::from_int(80), Fx::from_int(80)),
        half: Vec2Fx::new(Fx::from_int(40), Fx::from_int(40)),
        color: Color::White,
    };
    list.push_in(Space::Screen, 4, false, bar);
    list
}

fn encode(linear: f64) -> u8 {
    let l = linear.clamp(0.0, 1.0);
    let s = if l <= 0.0031308 {
        12.92 * l
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round() as u8
}

/// The lit value of the floor at pixel `(x, y)` of a 160 by 180 view centred on the light, at ambient 0.
fn lit(x: u32, y: u32) -> u8 {
    let dx = (f64::from(x) + 0.5 - 80.0) / 5.0;
    let dy = (f64::from(y) + 0.5 - 90.0) / 5.0;
    let d2 = (dx * dx + dy * dy) / (RADIUS * RADIUS);
    encode(if d2 < 1.0 {
        (1.0 - d2) * (1.0 - d2)
    } else {
        0.0
    })
}

fn near(got: [u8; 4], want: u8, at: &str) {
    let ok = got[..3].iter().all(|g| g.abs_diff(want) <= 3) && got[3] == 255;
    assert!(ok, "{at}: got {got:?}, want {want}");
}

#[test]
fn lights_apply_per_camera_and_target() {
    let mut plan = RenderPlan::default();
    let left = CameraDesc::new(view(light()))
        .viewport(Viewport::LEFT_HALF)
        .ambient(0);
    plan.camera(CameraId(0), left);
    let right = CameraDesc::new(view(far(100)))
        .viewport(Viewport::RIGHT_HALF)
        .ambient(255);
    plan.camera(CameraId(1), right);
    plan.camera(
        CameraId(2),
        CameraDesc::new(view(far(-100))).viewport(Viewport::quadrant(3)),
    );
    let target = TargetDesc::new([160, 180], view(light()))
        .layers(0..=0)
        .ambient(0);
    plan.target(TargetId(1), target);
    let list = scene();
    let frame = GameFrame::still(&list, &plan, view(far(0)), Some(Color::Black), 100, 1, 60);
    let mut capturer = Capturer::new().expect("gpu");
    let (image, report) = capturer.capture_frame(&frame, [320, 180]).unwrap();
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);

    // From the light's centre out past its radius, in camera 0 and in the target shown by camera 1.
    for (x, y) in [
        (81, 88),
        (86, 88),
        (91, 84),
        (95, 80),
        (70, 96),
        (81, 70),
        (110, 88),
        (40, 140),
    ] {
        near(
            image.pixel(x, y),
            lit(x, y),
            &format!("camera 0 at {x},{y}"),
        );
        near(
            image.pixel(160 + x, y.min(89)),
            lit(x, y.min(89)),
            &format!("target at {x},{y}"),
        );
    }
    near(
        image.pixel(240, 135),
        encode(100.0 / 255.0),
        "camera 2 at the game's ambient",
    );
    assert_eq!(
        image.pixel(20, 20),
        [255, 255, 255, 255],
        "screen items are unlit"
    );
}
