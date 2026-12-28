//! A cloud of splats as a draw item: which cloud it is, and the box around it.

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{SplatCloud3dId, SplatPack};

fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::from_int(x), Fx::from_int(y), Fx::from_int(z))
}

/// The raw value of 1.
const ONE: i32 = 1 << 16;
const FAR: i32 = 32_000 * ONE;
static PACK: SplatPack = SplatPack {
    blobs: &[&[], &[]],
    bounds: &[
        [[-ONE, 0, -3 * ONE], [3 * ONE, 2 * ONE, 3 * ONE]],
        [[-FAR; 3], [FAR; 3]],
    ],
};
static OTHER: SplatPack = SplatPack {
    blobs: PACK.blobs,
    bounds: PACK.bounds,
};
const CLOUD: SplatCloud3dId = SplatCloud3dId {
    pack: &PACK,
    index: 0,
};

/// The middle, from the origin, and half the size, in sixteenths.
fn sixteenths(found: Option<(WorldPos3, Vec3Fx)>) -> [[i32; 3]; 2] {
    let (middle, half) = found.expect("a box");
    let middle = WorldPos3::ORIGIN.delta_to(middle);
    [middle, half].map(|v| [v.x, v.y, v.z].map(|n| (n.raw() + 2048) >> 12))
}

#[test]
fn clouds_are_the_same_only_in_the_same_pack() {
    let other = SplatCloud3dId {
        pack: &OTHER,
        ..CLOUD
    };
    assert_eq!(CLOUD, CLOUD);
    assert_ne!(CLOUD, other);
    assert_ne!(CLOUD, SplatCloud3dId { index: 1, ..CLOUD });
    assert_eq!(format!("{CLOUD:?}"), "SplatCloud3dId(0)");
}

#[test]
fn the_box_moves_turns_and_grows_with_the_cloud() {
    let origin = WorldPos3::ORIGIN;
    let still = CLOUD.box_at(origin, QuatFx::IDENTITY, Vec3Fx::ONE);
    assert_eq!(sixteenths(still), [[16, 16, 0], [32, 16, 48]]);
    // A quarter turn about y takes x to -z and z to x. The cloud is mirrored in y by its scale first.
    let turn = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(90));
    let place = origin.offset(v(100, 0, 0));
    let moved = CLOUD.box_at(place, turn, v(2, -1, 1));
    assert_eq!(sixteenths(moved), [[1600, -16, -32], [48, 16, 64]]);
}

#[test]
fn a_huge_box_stops_at_the_largest_number_and_a_missing_cloud_has_none() {
    let huge = SplatCloud3dId { index: 1, ..CLOUD };
    let turn = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(45));
    let found = huge.box_at(WorldPos3::ORIGIN, turn, Vec3Fx::splat(Fx(FAR)));
    assert_eq!(found.map(|(_, half)| half.y), Some(Fx(i32::MAX)));
    let none = SplatCloud3dId { index: 2, ..CLOUD };
    assert_eq!(none.box_at(WorldPos3::ORIGIN, turn, Vec3Fx::ONE), None);
}
