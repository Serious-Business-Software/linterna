//! The passes that name, measure and outline what is in a 3D picture include its particles.

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Material3d, ParticleBlend3d, ParticleCloud3d, ParticleDraw3d,
    ParticleLook3d, Pose3d, Primitive3d, Projection3d,
};
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::d3::CapturePass3d;

const SIZE: [u32; 2] = [96, 96];

fn place(x: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::from_int(x), Fx::ZERO, Fx::from_int(z))
}

/// A cloud of two dots, 2 units wide: one ahead and one to the right. A unit is about ten pixels.
fn cloud(alpha: u8) -> DrawItem3d {
    let dot = |serial: u64, offset| ParticleDraw3d {
        serial,
        offset,
        velocity: Vec3Fx::ZERO,
        width: Fx::from_int(2),
        angle: Angle(0),
        color: Rgba::new(255, 255, 255, alpha),
        frame: 0,
        born: None,
    };
    DrawItem3d::Particles {
        cloud: ParticleCloud3d {
            origin: WorldPos3::ORIGIN,
            stamp: 0,
            look: ParticleLook3d::Soft,
            sprite: None,
            stretch: Fx::ONE,
            blend: ParticleBlend3d::Add,
            lit: true,
            glow: Fx::ONE,
            soft_floor: None,
            particles: vec![dot(1, place(0, -5)), dot(2, place(3, -5))],
        },
    }
}

/// A box 1 unit wide, 8 units ahead, behind the first dot, and the cloud.
fn scene(alpha: u8) -> DrawList3d {
    let mut list = DrawList3d::new();
    let ahead = WorldPos3::ORIGIN.offset(place(0, -10));
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(90),
        near: Fx::ONE,
        far: Fx::from_int(21),
    };
    list.set_camera(Camera3d::look_at(
        WorldPos3::ORIGIN,
        ahead,
        Vec3Fx::Y,
        projection,
    ));
    list.push(300, cloud(alpha));
    let block = DrawItem3d::Primitive {
        pose: Pose3d {
            pos: WorldPos3::ORIGIN.offset(place(0, -8)),
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::ONE,
        shape: Primitive3d::Box,
        material: Material3d::pbr(Color::White),
        cast_shadows: false,
    };
    list.push(4, block);
    list
}

fn index(x: usize, y: usize) -> usize {
    y * SIZE[0] as usize + x
}

#[test]
fn particles_have_an_id_a_depth_and_a_normal() {
    let mut capturer = Capturer::new().unwrap();
    let list = scene(255);
    let ids = capturer.capture_ids_3d(&list, SIZE).unwrap().ids;
    assert_eq!(ids[index(48, 48)], Some(300), "in front of the box");
    assert_eq!(ids[index(77, 48)], Some(300));
    assert_eq!(ids[index(62, 48)], None, "between the dots");
    assert_eq!(ids[index(48 + 9, 48 + 9)], None, "a dot is round");
    let depth = capturer.capture_depth_3d(&list, SIZE).unwrap().depth_metres;
    assert!((depth[index(48, 48)] - 5.0).abs() < 0.01);
    assert!((depth[index(77, 48)] - 5.0).abs() < 0.3);
    let empty = DrawList::default();
    let normals = capturer.capture_pass_3d(&list, &empty, SIZE, CapturePass3d::WorldNormal);
    let [x, y, z, _] = normals.unwrap().pixel(48, 48);
    assert!(
        x.abs_diff(128) < 4 && y.abs_diff(128) < 4 && z > 250,
        "to the camera"
    );
}

#[test]
fn particles_too_faint_to_see_do_not_hide_what_is_behind() {
    let mut capturer = Capturer::new().unwrap();
    let ids = capturer.capture_ids_3d(&scene(12), SIZE).unwrap().ids;
    assert_eq!(ids[index(48, 48)], Some(4));
    assert_eq!(ids[index(77, 48)], None);
}

#[test]
fn a_wireframe_outlines_each_particle() {
    let mut capturer = Capturer::new().unwrap();
    let empty = DrawList::default();
    let wires = capturer
        .capture_pass_3d(&scene(255), &empty, SIZE, CapturePass3d::Wireframe)
        .unwrap();
    let row: Vec<bool> = (0..96).map(|x| wires.pixel(x, 40)[0] > 128).collect();
    assert!(row[37..41].contains(&true) && row[55..60].contains(&true));
    assert!(row[65..70].contains(&true) && row[84..89].contains(&true));
    assert!(!row[72..82].contains(&true), "hollow");
}
