//! CL contract test 18: `RenderPlan::light_height` defaults to one half of each light's radius, clamps to
//! `1/16 ..= 4`, keeps the legacy path, and is named in the plan description when not the default; and
//! `Capturer::capture_normals` of a frame without normal maps reads back the flat clear of the normal buffer:
//! `(128, 128, 0, 0)` at every pixel (0 is stored as byte 128, rule 13).

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::RenderPlan;
use game::{Color, DrawItem, DrawList, View};
use render::capture::{Capturer, describe_plan};
use render::compose::GameFrame;

const SIZE: [u32; 2] = [320, 180];

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn view() -> View {
    View {
        center: pos(0, 0),
        half_height: Fx::from_int(9),
    }
}

/// A white floor and one light: a frame that runs the light pass.
fn lit() -> DrawList {
    let mut list = DrawList::default();
    let floor = DrawItem::Rect {
        center: pos(0, 0),
        half: Vec2Fx::new(Fx::from_int(20), Fx::from_int(10)),
        color: Color::White,
    };
    list.push(1, false, floor);
    let light = DrawItem::Light {
        center: pos(0, 0),
        radius: Fx::from_int(5),
        color: Color::Orange,
        intensity: 255,
    };
    list.push(2, false, light);
    list
}

fn with_height(h: Fx) -> RenderPlan {
    let mut plan = RenderPlan::default();
    plan.light_height(h);
    plan
}

#[test]
fn light_height_defaults_to_one_half_and_clamps() {
    assert_eq!(
        RenderPlan::default().light_height_fraction(),
        Fx::ratio(1, 2)
    );
    assert_eq!(
        with_height(Fx::ratio(3, 4)).light_height_fraction(),
        Fx::ratio(3, 4)
    );
    assert_eq!(
        with_height(Fx::ZERO).light_height_fraction(),
        Fx::ratio(1, 16)
    );
    assert_eq!(
        with_height(Fx::from_int(-2)).light_height_fraction(),
        Fx::ratio(1, 16)
    );
    assert_eq!(
        with_height(Fx::from_int(9)).light_height_fraction(),
        Fx::from_int(4)
    );
}

#[test]
fn light_height_keeps_the_legacy_path_and_draws_as_before() {
    let list = lit();
    let plain = RenderPlan::default();
    let high = with_height(Fx::from_int(2));
    assert!(high.is_plain());
    let mut capturer = Capturer::new().expect("gpu");
    let frame = |plan| GameFrame::still(&list, plan, view(), Some(Color::Black), 40, 0, 60);
    let (a, report_a) = capturer.capture_frame(&frame(&plain), SIZE).unwrap();
    let (b, report_b) = capturer.capture_frame(&frame(&high), SIZE).unwrap();
    assert!(report_a.legacy_path && report_b.legacy_path);
    // Nothing is normal-mapped, so the height changes nothing.
    assert_eq!(a.pixels, b.pixels);
}

#[test]
fn the_description_names_a_light_height_that_is_not_the_default() {
    let report = Default::default();
    let text = describe_plan(&with_height(Fx::ratio(3, 4)), &report);
    assert!(text.contains("light height 0.75"), "{text}");
    assert_eq!(
        describe_plan(&with_height(Fx::ratio(1, 2)), &report),
        "plan: default"
    );
    assert_eq!(
        describe_plan(&RenderPlan::default(), &report),
        "plan: default"
    );
}

#[test]
fn the_normal_buffer_of_a_frame_without_normal_maps_is_the_flat_clear() {
    let list = lit();
    let plan = RenderPlan::default();
    let mut capturer = Capturer::new().expect("gpu");
    for ambient in [40, 255] {
        let frame = GameFrame::still(&list, &plan, view(), Some(Color::Black), ambient, 0, 60);
        let normals = capturer.capture_normals(&frame, SIZE).unwrap();
        assert_eq!([normals.width, normals.height], SIZE);
        assert!(
            normals.pixels.chunks(4).all(|p| p == [128, 128, 0, 0]),
            "ambient {ambient}: {:?}",
            &normals.pixels[..8]
        );
    }
}
