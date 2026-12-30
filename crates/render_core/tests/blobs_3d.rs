//! A blob in the draw list moves between two ticks as one thing, and its shapes move within it.

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::Color;
use game::d3::{
    AlphaMode3d, Blob3, Camera3d, DrawItem3d, DrawList3d, Material3d, Pose3d, Projection3d,
};
use render_core::blob3d::BlobShape3d;
use render_core::frame3d::{DrawKind3d, build_frame_3d};

fn at(x: i32, z: i32) -> WorldPos3 {
    WorldPos3::from_units(Fx::from_int(x), Fx::ZERO, Fx::from_int(z))
}

fn balls(places: &[i32]) -> Blob3 {
    let mut blob = Blob3::new(Fx::ONE);
    for x in places {
        let place = Vec3Fx::new(Fx::from_int(*x), Fx::ZERO, Fx::ZERO);
        blob.ball(place, Fx::ONE, 0).unwrap();
    }
    blob
}

fn list(blobs: &[(i32, Blob3)], alpha_mode: AlphaMode3d) -> DrawList3d {
    let mut list = DrawList3d::new();
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(60),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    let camera = Camera3d::look_at(at(0, 0), at(0, -10), Vec3Fx::Y, projection);
    list.set_camera(camera);
    for (id, (x, blob)) in blobs.iter().enumerate() {
        let pose = Pose3d {
            pos: at(*x, -5),
            rot: QuatFx::IDENTITY,
        };
        let material = Material3d {
            alpha_mode,
            ..Material3d::pbr(Color::Green)
        };
        let item = DrawItem3d::Blob {
            pose,
            blob: blob.clone(),
            colors: Vec::new(),
            material,
            cells: 32,
            cast_shadows: true,
        };
        list.push(id as u32, item);
    }
    list
}

#[test]
fn a_blob_and_its_shapes_move_between_ticks() {
    let before = list(&[(0, balls(&[0])), (9, balls(&[4]))], AlphaMode3d::Opaque);
    let now = list(&[(2, balls(&[0])), (9, balls(&[6]))], AlphaMode3d::Opaque);
    let frame = build_frame_3d(&before, &now, 0.5, 1.0).unwrap();
    let kinds: Vec<_> = frame.opaque_draws.iter().map(|draw| draw.kind).collect();
    assert_eq!(kinds, [DrawKind3d::Blob(0), DrawKind3d::Blob(1)]);
    assert_eq!(frame.opaque_draws[0].cam_rel_pos, [1.0, 0.0, -5.0]);
    assert_eq!(frame.opaque_draws[0].scale, [1.0; 3]);
    assert_eq!(frame.blobs[0], BlobShape3d::new(&balls(&[0])));
    assert_eq!(frame.blobs[1], BlobShape3d::new(&balls(&[5])));
}

#[test]
fn a_blob_that_splits_shows_as_it_is_now() {
    let before = list(&[(0, balls(&[0, 0]))], AlphaMode3d::Opaque);
    let now = list(&[(3, balls(&[1]))], AlphaMode3d::Opaque);
    let frame = build_frame_3d(&before, &now, 0.5, 1.0).unwrap();
    // A part that left moves the middle of the rest, so the place does not slide either.
    assert_eq!(frame.opaque_draws[0].cam_rel_pos, [3.0, 0.0, -5.0]);
    assert_eq!(frame.blobs[0], BlobShape3d::new(&balls(&[1])));
}

#[test]
fn a_see_through_blob_is_sorted_with_the_see_through_items() {
    let glass = list(&[(0, balls(&[0]))], AlphaMode3d::Blend);
    let frame = build_frame_3d(&glass, &glass, 1.0, 1.0).unwrap();
    assert!(frame.opaque_draws.is_empty());
    assert_eq!(frame.transparent_draws[0].cam_space_z, -5.0);
}
