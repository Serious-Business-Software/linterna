//! Render contract conformance test 19: a small camera drawn over the main one shows what it draws alone at its
//! rectangle's size, and a mirror target drawn with `flip_y` shows the scene upside down. The references are
//! captures of single cameras, so no golden image is stored.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::render::{CameraDesc, CameraId, RenderPlan, TargetDesc, TargetId, Viewport};
use game::{Color, DrawItem, DrawList, Rgba, View};
use render::capture::Capturer;
use render::compare::{Class, check};
use render::compose::GameFrame;
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [320, 180];
const THIRD: Fx = Fx(21627);

fn view(x: i32, y: i32) -> View {
    View {
        center: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
        half_height: Fx::from_int(9),
    }
}

/// Shapes on layer 0 and, with `mirror`, target 1 drawn upside down 80 by 45 pixels over output pixels 0 to 80 by
/// 135 to 180 on layer 5.
fn scene(mirror: bool) -> DrawList {
    let mut list = DrawList::default();
    let colors = [Color::Red, Color::Green, Color::Blue, Color::White];
    for (i, c) in colors.into_iter().enumerate() {
        let i = i as i32;
        let rect = DrawItem::Rect {
            center: WorldPos::from_units(
                Fx::from_int(-9 + 6 * i) + THIRD,
                Fx::from_int(5 - 4 * i) + THIRD,
            ),
            half: Vec2Fx::new(Fx::from_int(3), Fx::from_int(2)),
            color: c,
        };
        list.push(i as u32 + 1, false, rect);
    }
    if mirror {
        let item = DrawItem::Target {
            center: WorldPos::from_units(Fx::from_int(-12), Fx(-442368)),
            half: Vec2Fx::new(Fx::from_int(4), Fx(147456)),
            target: TargetId(1),
            source: None,
            angle: Angle::ZERO,
            flip_x: false,
            flip_y: true,
            tint: Rgba::rgb(255, 255, 255),
            layer: 5,
        };
        list.push(9, false, item);
    }
    list
}

fn capture(list: &DrawList, plan: &RenderPlan, background: Color, size: [u32; 2]) -> RgbaImage {
    let mut capturer = Capturer::new().expect("gpu");
    let frame = GameFrame::still(list, plan, view(0, 0), Some(background), 255, 1, 60);
    let (image, report) = capturer.capture_frame(&frame, size).unwrap();
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    image
}

fn alone(view: View, background: Color, size: [u32; 2]) -> RgbaImage {
    let mut plan = RenderPlan::default();
    plan.camera(CameraId(0), CameraDesc::new(view).layers(0..=0));
    capture(&scene(false), &plan, background, size)
}

fn paste(image: &mut RgbaImage, part: &RgbaImage, at: [u32; 2], flip_y: bool) {
    for y in 0..part.height {
        let from = if flip_y { part.height - 1 - y } else { y };
        for x in 0..part.width {
            let i = (((at[1] + y) * image.width + at[0] + x) * 4) as usize;
            image.pixels[i..i + 4].copy_from_slice(&part.pixel(x, from));
        }
    }
}

#[test]
fn picture_in_picture_and_mirror() {
    let mut plan = RenderPlan::default();
    plan.camera(CameraId(0), CameraDesc::new(view(0, 0)));
    // Output pixels 200 to 300 by 11 to 67 (Fixed rule 5), cleared to the dim colour.
    let inset = Viewport {
        x: Fx(40960),
        y: Fx(4096),
        w: Fx(20480),
        h: Fx(20480),
    };
    assert_eq!(inset.pixels(SIZE), Some([200, 11, 100, 56]));
    let small = CameraDesc::new(view(6, -2))
        .viewport(inset)
        .layers(0..=0)
        .clear(Rgba::rgb(42, 47, 58));
    plan.camera(CameraId(1), small);
    let mirror = TargetDesc::new([80, 45], view(0, 0))
        .layers(0..=0)
        .clear(Rgba::rgb(10, 10, 12));
    plan.target(TargetId(1), mirror);
    let image = capture(&scene(true), &plan, Color::Black, SIZE);

    let mut expected = alone(view(0, 0), Color::Black, SIZE);
    paste(
        &mut expected,
        &alone(view(6, -2), Color::Dim, [100, 56]),
        [200, 11],
        false,
    );
    paste(
        &mut expected,
        &alone(view(0, 0), Color::Black, [80, 45]),
        [0, 135],
        true,
    );
    check(&image, &expected, Class::Near).unwrap();
}
