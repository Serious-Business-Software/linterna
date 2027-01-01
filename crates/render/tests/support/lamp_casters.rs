//! Flat and round things that can stand between a lamp and a floor.
#![allow(dead_code)]

use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx};
use game::d3::{DrawItem3d, DrawList3d, Pose3d, Primitive3d};

use super::every_kind::Things;
use super::lamps::{at, grey};

/// The flat things: each is 1.6 units wide, and only one of its sides is there.
pub const FLAT: [&str; 4] = ["plane", "packed model", "skinned model", "generated mesh"];

/// A pose at a place, turned about the x axis.
pub fn leant(place: [i32; 3], degrees: i32) -> Pose3d {
    Pose3d {
        pos: at(place),
        rot: QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_degrees(degrees)),
    }
}

/// Puts one of the flat things into a list, lying with its side up or down.
pub fn push_flat(
    list: &mut DrawList3d,
    things: &Things,
    (which, id): (usize, u32),
    (place, up): ([i32; 3], bool),
    both_sides: bool,
) {
    let mut own = grey();
    own.double_sided = both_sides;
    // A plane looks up by itself, and the others to the front.
    let here = match (which, up) {
        (0, true) => leant(place, 0),
        (0, false) => leant(place, 180),
        (_, true) => leant(place, -90),
        (_, false) => leant(place, 90),
    };
    if which == 0 {
        let plane = DrawItem3d::Primitive {
            pose: here,
            scale: Vec3Fx::splat(Fx::ratio(16, 10)),
            shape: Primitive3d::Plane,
            material: own,
            cast_shadows: true,
        };
        return list.push(id, plane);
    }
    let mut made = DrawList3d::new();
    things.push(&mut made, [0, 3, 6, 7][which]);
    let mut item = made.items()[0].2.clone();
    match &mut item {
        DrawItem3d::Mesh {
            pose,
            material_override,
            ..
        } => (*pose, *material_override) = (here, Some(own)),
        DrawItem3d::SkinnedMesh {
            pose,
            material_override,
            skin_pose,
            morph_weights,
            ..
        } => {
            (*pose, *material_override) = (here, Some(own));
            *skin_pose = list.push_skin_pose(&[Affine3::IDENTITY]);
            *morph_weights = list.push_morph_weights(&[]);
        }
        DrawItem3d::GeneratedMesh { pose, material, .. } => (*pose, *material) = (here, own),
        _ => unreachable!(),
    }
    list.push(id, item);
}
