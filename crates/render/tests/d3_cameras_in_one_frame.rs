//! Several 3D cameras in one picture each keep their own numbers, and nothing stays from the picture before.

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Environment3d, Light3dKind, Material3d, Pose3d, Primitive3d,
    Projection3d,
};
use game::render::{Detail, Viewport};
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::readback::RgbaImage;

/// A camera at the middle that looks along x or z, with its part of the picture.
type View = (i32, i32, Viewport);

const AHEAD: View = (0, -4, Viewport::LEFT_HALF);
const BACK: View = (0, 4, Viewport::RIGHT_HALF);
const SIDE: View = (4, 0, Viewport::FULL);

/// Boxes of other colours all round under a sun, so that every way to look is another picture with its own shadows.
fn scene(views: &[View]) -> DrawList3d {
    let mut list = DrawList3d::new();
    list.set_environment(Environment3d {
        ambient_intensity: Fx::ONE,
        ..Environment3d::default()
    });
    let at = |x: i32, y: i32, z: i32| {
        WorldPos3::from_units(Fx::from_int(x), Fx::from_int(y), Fx::from_int(z))
    };
    for &(x, z, viewport) in views {
        let projection = Projection3d::Perspective {
            fov_y: Angle::from_degrees(60),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(50),
        };
        let middle = WorldPos3::default();
        let mut camera = Camera3d::look_at(middle, at(x, 0, z), Vec3Fx::Y, projection);
        camera.viewport = viewport;
        list.add_camera(camera);
    }
    let sun = Light3dKind::Directional {
        direction: Vec3Fx::new(Fx::ratio(1, 2), -Fx::ONE, Fx::ratio(1, 3)),
    };
    list.push(
        100,
        DrawItem3d::Light {
            kind: sun,
            color: Color::White,
            intensity: Fx::from_int(3),
            shadows: true,
        },
    );
    let boxes = [
        (0, 0, -5, Rgba::rgb(230, 40, 30)),
        (1, 1, 5, Rgba::rgb(30, 60, 230)),
        (5, 0, 1, Rgba::rgb(40, 200, 60)),
    ];
    for (id, (x, y, z, color)) in (1..).zip(boxes) {
        let item = DrawItem3d::Primitive {
            pose: Pose3d {
                pos: at(x, y, z),
                rot: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(25)),
            },
            scale: Vec3Fx::splat(Fx::from_int(2)),
            shape: Primitive3d::Box,
            material: Material3d::pbr(Color::Rgba(color)),
            cast_shadows: true,
        };
        list.push(id, item);
    }
    list
}

fn picture(from: &mut Capturer, views: &[View], detail: Detail, size: [u32; 2]) -> RgbaImage {
    from.composer().set_detail(detail);
    let image = from.capture_3d(&scene(views), &DrawList::default(), size);
    image.unwrap()
}

#[test]
fn the_order_of_cameras_side_by_side_makes_no_difference() {
    let mut cap = Capturer::new().unwrap();
    let size = [320, 180];
    for detail in [Detail::Full, Detail::Low] {
        let one = picture(&mut cap, &[AHEAD, BACK], detail, size);
        let other = picture(&mut cap, &[BACK, AHEAD], detail, size);
        assert!(one == other, "{detail:?}");
        let (left, right) = (one.pixel(80, 90), one.pixel(240, 90));
        assert!(left[0] > left[2] + 10, "{detail:?}: {left:?} is red");
        assert!(right[2] > right[0] + 10, "{detail:?}: {right:?} is blue");
    }
}

#[test]
fn a_picture_has_nothing_of_the_one_before() {
    let mut kept = Capturer::new().unwrap();
    let (small, large) = ([160, 90], [320, 180]);
    for (views, detail, size) in [
        (&[AHEAD, BACK][..], Detail::Low, large),
        (&[AHEAD, BACK], Detail::Low, large),
        (&[BACK, AHEAD], Detail::Low, large),
        (&[SIDE], Detail::Low, large),
        (&[SIDE], Detail::Medium, large),
        (&[AHEAD, BACK], Detail::Medium, small),
        (&[AHEAD, BACK], Detail::Full, small),
        (&[AHEAD, BACK], Detail::Low, [161, 91]),
        // Half of both sizes is the same small picture.
        (&[AHEAD, BACK], Detail::Low, [162, 92]),
        // The left half is as large in both, and the small picture is not the same.
        (&[AHEAD], Detail::Low, [160, 90]),
        (&[(4, 0, Viewport::LEFT_HALF)], Detail::Low, [161, 90]),
        (&[], Detail::Low, large),
        (&[SIDE, AHEAD], Detail::Low, large),
    ] {
        let image = picture(&mut kept, views, detail, size);
        let fresh = picture(&mut Capturer::new().unwrap(), views, detail, size);
        assert!(
            image == fresh,
            "{} views, {detail:?}, {size:?}",
            views.len()
        );
    }
}
