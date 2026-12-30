//! What a dig would change, over the ground: the ground that would go and the hole it would leave, in the picture alone.

use fixed::{Fx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, CellSize3, DrawItem3d, DrawList3d, Environment3d, Field3, FieldDef3, FieldEdit3,
    FieldLook3d, Projection3d, Shape3, Sky3d, Tonemap3d,
};
use game::{Color, DrawList, Rgba};
use render::capture::{CapturePass3d, Capturer};
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [160, 160];
const RED: Color = Color::Rgba(Rgba::new(255, 0, 0, 128));

fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    let m = Fx::from_int;
    Vec3Fx::new(m(x), m(y), m(z))
}

/// Level ground at height 1/8.
fn ground() -> Field3 {
    Field3::new(FieldDef3 {
        cell: CellSize3::Quarter,
        samples: [64, 32, 64],
        origin: WorldPos3::ORIGIN.offset(v(-8, -4, -8)),
        base: Shape3::ground(Fx::ratio(1, 8)),
        edited_chunks: 100,
    })
    .unwrap()
}

/// A flat view of the green ground from straight above, 16 metres high, or from the front.
fn scene(eye: Vec3Fx) -> DrawList3d {
    let mut list = DrawList3d::new();
    let flat = Projection3d::Orthographic {
        half_height: Fx::from_int(5),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    let eye = WorldPos3::ORIGIN.offset(eye);
    let up = Vec3Fx::new(Fx::ZERO, Fx::ratio(3, 5), Fx::ratio(-4, 5));
    list.set_camera(Camera3d::look_at(eye, WorldPos3::ORIGIN, up, flat));
    list.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Rgba(Rgba::rgb(0, 0, 0))),
        ambient_intensity: Fx::ONE,
        fog: None,
        tonemap: Tonemap3d::None,
    });
    let field = DrawItem3d::Field {
        field: ground(),
        look: FieldLook3d::colors(&[Color::Rgba(Rgba::rgb(0, 200, 0))]),
        cast_shadows: false,
    };
    list.push(1, field);
    list
}

fn picture(cap: &mut Capturer, list: &DrawList3d) -> RgbaImage {
    cap.capture_3d(list, &DrawList::default(), SIZE).unwrap()
}

/// How red the picture is `x` and `y` metres from its middle.
fn red(image: &RgbaImage, x: f32, y: f32) -> u8 {
    image.pixel((80.0 + 16.0 * x) as u32, (80.0 + 16.0 * y) as u32)[0]
}

#[test]
fn the_ground_that_would_go_is_marked_and_its_hole_shows_through() {
    let mut cap = Capturer::new().unwrap();
    let mut list = scene(v(0, 16, 0));
    let plain = picture(&mut cap, &list);
    let ball = FieldEdit3::carve(Shape3::ball(Fx::from_int(2)));
    list.push_field_preview(ground().preview(&ball).unwrap(), RED);
    let marked = picture(&mut cap, &list);
    for (x, y) in [(0.0, 0.0), (1.6, 0.0), (0.0, -1.6), (-1.2, 1.2)] {
        assert_eq!(red(&plain, x, y), 0);
        assert!(red(&marked, x, y) > 120, "{x} {y}");
    }
    for (x, y) in [(2.4, 0.0), (0.0, -2.4), (1.8, 1.8)] {
        assert_eq!(red(&marked, x, y), 0, "{x} {y}");
    }
    // The near side alone would be weaker than with the bottom of the hole behind it.
    let mut deep = scene(v(0, 16, 0));
    let below = FieldEdit3::carve(Shape3::ball(Fx::ONE).at(v(0, -2, 0)));
    deep.push_field_preview(ground().preview(&below).unwrap(), RED);
    let under = red(&picture(&mut cap, &deep), 0.0, 0.0);
    assert!(under > 40 && red(&marked, 0.0, 0.0) > under + 20, "{under}");
    assert_eq!(picture(&mut cap, &list).pixels, marked.pixels);
}

#[test]
fn an_addition_shows_above_the_ground_and_paint_on_it() {
    let mut cap = Capturer::new().unwrap();
    let ball = Shape3::ball(Fx::from_int(2)).made_of(1);
    for (edit, height) in [
        (FieldEdit3::fill(ball.clone()), 1),
        (FieldEdit3::paint(ball), 0),
    ] {
        let mut list = scene(v(0, 0, 16));
        list.push_field_preview(ground().preview(&edit).unwrap(), RED);
        let image = picture(&mut cap, &list);
        let above = red(&image, 0.0, -1.0);
        assert_eq!(above > 60, height == 1, "{above}");
        assert_eq!(red(&image, 0.0, -2.5), 0);
    }
}

#[test]
fn only_the_picture_has_it() {
    let mut cap = Capturer::new().unwrap();
    let plain = scene(v(0, 16, 0));
    let mut list = plain.clone();
    let ball = FieldEdit3::fill(Shape3::ball(Fx::from_int(2)));
    list.push_field_preview(ground().preview(&ball).unwrap(), RED);
    assert_ne!(
        picture(&mut cap, &list).pixels,
        picture(&mut cap, &plain).pixels
    );
    for pass in [CapturePass3d::Depth, CapturePass3d::ObjectId] {
        let mut shot = |list| {
            let image = cap.capture_pass_3d(list, &DrawList::default(), SIZE, pass);
            image.unwrap().pixels
        };
        assert!(shot(&plain) == shot(&list), "{pass:?}");
    }
}

#[test]
fn a_list_keeps_as_many_triangles_as_it_may() {
    let mut list = DrawList3d::new();
    let nothing = ground().preview(&FieldEdit3::carve(Shape3::ball(Fx::ONE).at(v(0, 5, 0))));
    list.push_field_preview(nothing.unwrap(), RED);
    assert!(list.is_empty());
    let mut one = ground()
        .preview(&FieldEdit3::carve(Shape3::ball(Fx::ONE)))
        .unwrap();
    list.push_field_preview(one.clone(), RED);
    assert!(!list.is_empty());
    let first = one.triangles[0];
    one.triangles = vec![first; DrawList3d::MAX_PREVIEW_TRIANGLES];
    list.push_field_preview(one, RED);
    assert_eq!(list.field_previews().len(), 1);
    list.clear();
    assert!(list.is_empty());
}
