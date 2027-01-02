//! Captures of one size and kind are drawn into one texture, and each is the picture that a new capturer gives.

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{Camera3d, DrawItem3d, DrawList3d, Material3d, Pose3d, Primitive3d, Projection3d};
use game::{Color, DrawList};
use render::capture::{CapturePass3d, Capturer};
use render::readback::RgbaImage;

/// A box that stands somewhere else, or not at all, so that whatever a capture leaves in the texture shows in the next.
fn scene(place: Option<i32>) -> DrawList3d {
    let mut list = DrawList3d::default();
    let ahead = WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-5));
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(60),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    let camera = Camera3d::look_at(WorldPos3::default(), ahead, Vec3Fx::Y, projection);
    list.set_camera(camera);
    if let Some(x) = place {
        let item = DrawItem3d::Primitive {
            pose: Pose3d {
                pos: ahead.offset(Vec3Fx::X * Fx::from_int(x)),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::ONE,
            shape: Primitive3d::Box,
            material: Material3d::pbr(Color::Red),
            cast_shadows: false,
        };
        list.push(7, item);
    }
    list
}

fn picture(
    from: &mut Capturer,
    list: &DrawList3d,
    size: [u32; 2],
    pass: CapturePass3d,
) -> RgbaImage {
    let image = from.capture_pass_3d(list, &DrawList::default(), size, pass);
    image.unwrap()
}

#[test]
fn one_target_for_captures_of_a_size_and_a_kind() {
    use CapturePass3d::{Color as Picture, ObjectId, Wireframe};
    let mut kept = Capturer::new().unwrap();
    // 127 pixels leave a gap at the end of each row of the buffer, and 128 do not.
    let (odd, even) = ([127, 95], [128, 96]);
    for (size, pass, place, made) in [
        (odd, Picture, Some(-1), 1),
        (odd, Picture, Some(1), 1),
        (odd, Picture, None, 1),
        (even, Picture, Some(0), 2),
        (even, ObjectId, Some(0), 3),
        (even, Wireframe, Some(-1), 3),
        (even, ObjectId, None, 3),
        (odd, ObjectId, Some(1), 4),
        (odd, Picture, Some(1), 5),
    ] {
        let list = scene(place);
        let image = picture(&mut kept, &list, size, pass);
        assert_eq!(kept.targets_made(), made, "{size:?} {pass:?}");
        let fresh = picture(&mut Capturer::new().unwrap(), &list, size, pass);
        assert!(image == fresh, "{size:?} {pass:?} {place:?}");
    }
}

/// A size that no graphics card takes is refused before the kept target is touched.
#[test]
fn a_refused_size_leaves_the_target() {
    let mut kept = Capturer::new().unwrap();
    let list = scene(Some(0));
    let first = picture(&mut kept, &list, [64, 48], CapturePass3d::Color);
    for size in [[0, 48], [1 << 20, 48]] {
        let refused = kept.capture_3d(&list, &DrawList::default(), size);
        assert!(refused.is_err());
    }
    let again = picture(&mut kept, &list, [64, 48], CapturePass3d::Color);
    assert!(first == again);
    assert_eq!(kept.targets_made(), 1);
}
