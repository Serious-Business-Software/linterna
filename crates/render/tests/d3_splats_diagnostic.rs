//! The passes that name, measure and outline what is in a 3D picture include its splats.

use assets3d::{SPLATS_IN_BLOCK, Splat3d, SplatBlock3d, SplatCloudAsset3d};
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Material3d, Pose3d, Primitive3d, Projection3d,
    SplatCloud3dId, SplatPack,
};
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::d3::CapturePass3d;

const SIZE: [u32; 2] = [96, 96];

fn place(x: i32, z: i32) -> WorldPos3 {
    WorldPos3::from_units(Fx::from_int(x), Fx::ZERO, Fx::from_int(z))
}

/// Flat round splats that face along z, at these places, whose standard deviation is exp(-0.5): 0.61 units.
fn cloud(places: &[[f32; 3]], alpha: u8, rot: QuatFx) -> DrawItem3d {
    let splat = |p: &[f32; 3]| Splat3d {
        place: p.map(|v| ((v + 16.0) * 1024.0) as u16),
        left_out: 3,
        turn: [128; 3],
        size: [152, 152, 40],
        color: [255, 255, 255, alpha],
    };
    let block = SplatBlock3d {
        origin: [(-16.0f32).to_bits(); 3],
        step: (1.0f32 / 1024.0).to_bits(),
    };
    let asset = SplatCloudAsset3d {
        blocks: vec![block; places.len().div_ceil(SPLATS_IN_BLOCK)],
        splats: places.iter().map(splat).collect(),
    };
    let blob: &'static [u8] = Vec::leak(asset.encode().unwrap());
    let pack = Box::leak(Box::new(SplatPack {
        blobs: Vec::leak(vec![blob]),
        bounds: &[[[-65_536; 3], [65_536; 3]]],
    }));
    DrawItem3d::SplatCloud {
        pose: Pose3d {
            pos: place(0, -5),
            rot,
        },
        scale: Vec3Fx::ONE,
        cloud: SplatCloud3dId { pack, index: 0 },
        tint: Color::White,
        cast_shadows: false,
    }
}

/// A box 1 unit wide, 8 units ahead, and a cloud 5 units ahead. There a unit is about ten pixels.
fn scene(cloud: DrawItem3d, projection: Projection3d) -> DrawList3d {
    let mut list = DrawList3d::new();
    let (eye, ahead) = (WorldPos3::ORIGIN, place(0, -10));
    list.set_camera(Camera3d::look_at(eye, ahead, Vec3Fx::Y, projection));
    list.push(300, cloud);
    let block = DrawItem3d::Primitive {
        pose: Pose3d {
            pos: place(0, -8),
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::ONE,
        shape: Primitive3d::Box,
        material: Material3d::pbr(Color::Rgba(Rgba::new(255, 255, 255, 255))),
        cast_shadows: false,
    };
    list.push(4, block);
    list
}

fn wide() -> Projection3d {
    Projection3d::Perspective {
        fov_y: Angle::from_degrees(90),
        near: Fx::ONE,
        far: Fx::from_int(21),
    }
}

fn index(x: usize, y: usize) -> usize {
    y * SIZE[0] as usize + x
}

#[test]
fn splats_have_an_id_and_a_depth_whatever_their_order() {
    let mut capturer = Capturer::new().unwrap();
    // The first is ahead, the second to the right of it, and the third behind the first.
    let mut places = [[0.0, 0.0, 0.0], [3.0, 0.0, 0.0], [0.0, 0.0, -2.0]];
    for _ in 0..2 {
        let list = scene(cloud(&places, 255, QuatFx::IDENTITY), wide());
        let ids = capturer.capture_ids_3d(&list, SIZE).unwrap().ids;
        assert_eq!(ids[index(48, 48)], Some(300), "in front of the box");
        assert_eq!(ids[index(76, 48)], Some(300));
        assert_eq!(ids[index(62, 48)], None, "between the splats");
        let depth = capturer.capture_depth_3d(&list, SIZE).unwrap().depth_metres;
        assert!((depth[index(48, 48)] - 5.0).abs() < 0.02);
        assert!((depth[index(76, 48)] - 5.0).abs() < 0.02);
        assert_eq!(depth[index(62, 48)], 21.0);
        places.reverse();
    }
}

#[test]
fn a_slanted_splat_is_nearer_on_one_side_and_faces_its_way() {
    let mut capturer = Capturer::new().unwrap();
    let empty = DrawList::default();
    let flat = Projection3d::Orthographic {
        half_height: Fx::from_int(5),
        near: Fx::ONE,
        far: Fx::from_int(21),
    };
    // Turned about y, so that the right side comes nearer or goes farther.
    for (degrees, nearer) in [(-45, 1.0), (45, -1.0)] {
        let turn = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(degrees));
        for projection in [wide(), flat] {
            let list = scene(cloud(&[[0.0; 3]], 255, turn), projection);
            let depth = capturer.capture_depth_3d(&list, SIZE).unwrap().depth_metres;
            let slope = depth[index(44, 48)] - depth[index(51, 48)];
            // Seven pixels are about 0.73 units, and as much in depth.
            assert!((0.5..1.0).contains(&(slope * nearer)), "{degrees} {slope}");
            let normals = capturer
                .capture_pass_3d(&list, &empty, SIZE, CapturePass3d::WorldNormal)
                .unwrap();
            let [x, y, z, _] = normals.pixel(48, 48);
            let side = (128.0 - nearer * 90.0) as u8;
            assert!(x.abs_diff(side) < 5, "{degrees} {x} {y} {z}");
            assert!(y.abs_diff(128) < 4 && z.abs_diff(218) < 5, "{x} {y} {z}");
        }
    }
}

#[test]
fn splats_too_faint_to_see_do_not_hide_what_is_behind() {
    let mut capturer = Capturer::new().unwrap();
    let list = scene(
        cloud(&[[0.0; 3], [3.0, 0.0, 0.0]], 60, QuatFx::IDENTITY),
        wide(),
    );
    let ids = capturer.capture_ids_3d(&list, SIZE).unwrap().ids;
    assert_eq!(ids[index(48, 48)], Some(4));
    assert_eq!(ids[index(76, 48)], None);
}

#[test]
fn a_wireframe_outlines_each_splat() {
    let mut capturer = Capturer::new().unwrap();
    let empty = DrawList::default();
    let list = scene(cloud(&[[3.0, 0.0, 0.0]], 255, QuatFx::IDENTITY), wide());
    let wires = capturer
        .capture_pass_3d(&list, &empty, SIZE, CapturePass3d::Wireframe)
        .unwrap();
    // The outline is 16.5 pixels from the middle at 76.8.
    let row: Vec<bool> = (0..96).map(|x| wires.pixel(x, 48)[0] > 128).collect();
    assert!(row[59..63].contains(&true) && row[91..95].contains(&true));
    assert!(!row[64..90].contains(&true), "hollow");
}

#[test]
fn a_game_without_splats_makes_no_pipeline_for_them() {
    let mut capturer = Capturer::new().unwrap();
    let mut list = DrawList3d::new();
    for (_, _, item) in &scene(cloud(&[[0.0; 3]], 255, QuatFx::IDENTITY), wide()).items()[1..] {
        list.push(1, item.clone());
    }
    capturer.capture_ids_3d(&list, SIZE).unwrap();
    assert!(!capturer.composer().d3().has_splat_pipelines());
}
