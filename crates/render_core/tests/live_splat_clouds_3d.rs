//! A cloud that a skeleton moves: its bones are smoothed between ticks like those of a model.

use fixed::{Affine3, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::Color;
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, DrawSlice3d, Pose3d, Projection3d, SplatCloud3dId,
    SplatLight3d, SplatPack,
};
use render_core::frame3d::{Frame3d, build_frame_3d};

static PACK: SplatPack = SplatPack {
    blobs: &[],
    bounds: &[],
};

fn moved(x: i32) -> Affine3 {
    let by = Vec3Fx::new(Fx::from_int(x), Fx::ZERO, Fx::ZERO);
    Affine3::from_trs(by, QuatFx::IDENTITY, Vec3Fx::ONE)
}

/// Clouds with ids from 0, each with an index in the pack and the places of its bones.
fn list(clouds: &[(u16, &[i32])], snap: bool) -> DrawList3d {
    let mut list = DrawList3d::new();
    list.set_camera(Camera3d::look_at(
        WorldPos3::ORIGIN,
        WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-1)),
        Vec3Fx::Y,
        Projection3d::Orthographic {
            half_height: Fx::ONE,
            near: Fx::ZERO,
            far: Fx::from_int(9),
        },
    ));
    for (id, (index, bones)) in (0..).zip(clouds) {
        let bones: Vec<Affine3> = bones.iter().map(|&x| moved(x)).collect();
        let skin_pose = match bones.is_empty() {
            true => DrawSlice3d::default(),
            false => list.alloc_skin_pose(&bones),
        };
        let item = DrawItem3d::LiveSplatCloud {
            pose: Pose3d::default(),
            scale: Vec3Fx::ONE,
            cloud: SplatCloud3dId {
                pack: &PACK,
                index: *index,
            },
            tint: Color::White,
            light: Some(SplatLight3d::default()),
            skin_pose,
            cast_shadows: false,
        };
        match snap {
            true => list.push_snapped(id, item),
            false => list.push(id, item),
        }
    }
    list
}

/// Where each bone of a cloud is along x.
fn bones(frame: &Frame3d, cloud: usize) -> Option<Vec<f32>> {
    let palette = frame.splats[cloud].palette?;
    let bones = &frame.skin_palettes[palette as usize];
    Some(bones.iter().map(|rows| rows[0][3]).collect())
}

fn halfway(before: &DrawList3d, now: &DrawList3d) -> Frame3d {
    build_frame_3d(before, now, 0.5, 1.0).unwrap()
}

#[test]
fn bones_move_between_ticks_and_each_cloud_has_its_own() {
    let before = list(&[(0, &[0, 10]), (0, &[4])], false);
    let now = list(&[(0, &[2, 20]), (0, &[8])], false);
    let frame = halfway(&before, &now);
    assert_eq!(bones(&frame, 0), Some(vec![1.0, 15.0]));
    assert_eq!(bones(&frame, 1), Some(vec![6.0]));
}

#[test]
fn a_cloud_without_a_pose_has_no_bones() {
    let plain = list(&[(0, &[])], false);
    assert_eq!(bones(&halfway(&plain, &plain), 0), None);
    // Nothing to move from.
    let posed = list(&[(0, &[6])], false);
    assert_eq!(bones(&halfway(&plain, &posed), 0), Some(vec![6.0]));
    assert_eq!(bones(&halfway(&posed, &plain), 0), None);
}

#[test]
fn bones_jump_when_they_cannot_be_matched() {
    let before = list(&[(0, &[0, 0])], false);
    let fewer = list(&[(0, &[6])], false);
    let other = list(&[(1, &[6, 6])], false);
    let snapped = list(&[(0, &[6, 6])], true);
    assert_eq!(bones(&halfway(&before, &fewer), 0), Some(vec![6.0]));
    for now in [other, snapped] {
        assert_eq!(bones(&halfway(&before, &now), 0), Some(vec![6.0; 2]));
    }
}

#[test]
fn light_falls_on_it_as_on_other_things_unless_it_is_told_otherwise() {
    let light = SplatLight3d::default();
    assert_eq!((light.baked, light.strength), (Fx::ZERO, Fx::ONE));
}
