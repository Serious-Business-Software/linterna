//! The shadow of a cloud follows its bones, and so do the captures that name and measure what is in a picture. What is
//! wrong with bones is said once.

mod support {
    pub mod live_splats;
}
use assets3d::{
    ChunkCodec, L3d2ChunkSpec, L3d2Header, L3dView, SplatExtras3d, write_l3d2_container,
};
use fixed::{Affine3, Fx, QuatFx, Vec3Fx, WorldPos, WorldPos3};
use game::d3::{DrawItem3d, DrawList3d, Material3d, Pose3d, Primitive3d, SplatCloud3dId};
use game::render::{Detail, RenderPlan};
use game::{DrawList, View};
use render::capture::Capturer;
use render::d3::{CapturePass3d, Renderer3d};

use render::gpu::Gpu;
use render_core::game_frame::GameFrame;
use support::live_splats::*;

const RED: [u8; 4] = [255, 0, 0, 255];
const STAY: Affine3 = Affine3::IDENTITY;

/// A small dense square with one bone.
fn patch() -> SplatCloud3dId {
    pack(wall(20, 0.4, RED), &skin(1, (0..400).map(|_| 0)))
}

/// A white wall 5 units ahead, in the light of a sun from the front left.
fn lit_wall() -> DrawList3d {
    let mut list = seen_from(at(0, 0, 0), flat());
    list.push(1, sun(way(100, 0, -100), true));
    let board = DrawItem3d::Primitive {
        pose: Pose3d {
            pos: at(0, 0, -510),
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::new(Fx::from_int(9), Fx::from_int(9), Fx::ratio(1, 5)),
        shape: Primitive3d::Box,
        material: Material3d::pbr(WHITE),
        cast_shadows: true,
    };
    list.push(2, board);
    list
}

/// Whether there is shade at places up and down the line where the shadow of a cloud at x = -1.5 falls.
fn shade(cap: &mut Capturer, cloud: SplatCloud3dId, pos: WorldPos3, bone: Affine3) -> [bool; 3] {
    let without = picture(cap, &lit_wall());
    let mut list = lit_wall();
    push(&mut list, 3, live(cloud, pos, None), &[bone], true);
    let with = picture(cap, &list);
    [100, 0, -100].map(|y| {
        // The cloud is 2 units before the wall, so its shadow is 2 units to the right of it.
        let (x, y) = (80 + 20, (80 - y * 2 / 5) as u32);
        assert!(without.pixel(x, y)[0] > 100);
        with.pixel(x, y)[0] < without.pixel(x, y)[0] / 2
    })
}

#[test]
fn a_shadow_goes_with_the_bones() {
    let mut cap = Capturer::new().unwrap();
    let (id, pos) = (patch(), at(-150, 0, -300));
    assert_eq!(shade(&mut cap, id, pos, STAY), [false, true, false]);
    let up = moved(way(0, 100, 0));
    assert_eq!(shade(&mut cap, id, pos, up), [true, false, false]);
    // The cloud's own place is far away. The shadow map covers what the bones make of it.
    let back = moved(way(0, 3_900, 0));
    assert_eq!(
        shade(&mut cap, id, at(-150, -4_000, -300), back),
        [false, false, true]
    );
}

#[test]
fn a_shadow_goes_with_the_bones_at_every_level_of_detail() {
    let mut cap = Capturer::new().unwrap();
    let id = pack(wall(260, 0.4, RED), &skin(1, (0..67_600).map(|_| 0)));
    let up = moved(way(0, 100, 0));
    for detail in Detail::ALL {
        cap.composer().set_detail(detail);
        let found = shade(&mut cap, id, at(-150, 0, -300), up);
        assert_eq!(found, [true, false, false], "{detail:?}");
    }
}

#[test]
fn captures_name_and_measure_splats_where_the_bones_have_them() {
    let mut cap = Capturer::new().unwrap();
    let id = patch();
    let mut list = seen_from(at(0, 0, 0), flat());
    let pos = at(0, 0, -300);
    let up = moved(way(0, 100, 100));
    let turned = turned(Vec3Fx::Y, 45);
    push(&mut list, 7, live(id, pos, None), &[up], false);
    push(&mut list, 7, live(id, pos, None), &[turned], false);
    let index = |x: usize, y: usize| y * SIZE[0] as usize + x;
    // A picture first, whose poses are for another moment.
    picture(&mut cap, &list);
    let ids = cap.capture_ids_3d(&list, SIZE).unwrap().ids;
    let found = [40, 80, 120].map(|y| ids[index(80, y)]);
    assert_eq!(found, [Some(7), Some(7), None]);
    let depth = cap.capture_depth_3d(&list, SIZE).unwrap().depth_metres;
    assert!((depth[index(80, 40)] - 2.0).abs() < 0.02);
    assert!((depth[index(80, 80)] - 3.0).abs() < 0.02);
    let pass = CapturePass3d::WorldNormal;
    let normals = cap.capture_pass_3d(&list, &DrawList::default(), SIZE, pass);
    let [x, y, z, _] = normals.unwrap().pixel(80, 80);
    let near = |a: u8, b: u8| a.abs_diff(b) < 5;
    assert!(near(x, 218) && near(y, 128) && near(z, 218), "{x} {y} {z}");
    let wires = cap.capture_pass_3d(&list, &DrawList::default(), SIZE, CapturePass3d::Wireframe);
    let wires = wires.unwrap();
    let any = |ys: std::ops::Range<u32>| ys.into_iter().any(|y| wires.pixel(80, y)[0] > 128);
    assert!(any(30..50) && !any(110..130));
}

/// What a renderer says while it draws the cloud in three frames.
fn said(id: SplatCloud3dId) -> Vec<String> {
    let gpu = Gpu::new_headless().unwrap();
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut renderer = Renderer3d::new(&gpu, format);
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: SIZE[0],
            height: SIZE[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let target = texture.create_view(&Default::default());
    let mut list = seen_from(at(0, 0, 0), flat());
    let item = live(id, at(0, 0, -300), None);
    push(&mut list, 1, item, &[moved(way(0, 100, 0))], false);
    let (flat, plan) = (DrawList::default(), RenderPlan::default());
    let view = View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: Fx::ONE,
    };
    let mut frame = GameFrame::still(&flat, &plan, view, None, 255, 0, 60);
    (frame.prev_3d, frame.curr_3d) = (&list, &list);
    let mut said = Vec::new();
    for _ in 0..3 {
        renderer.render_game_frame(&gpu, &target, SIZE, &frame, false);
        said.append(&mut renderer.take_splat_messages());
    }
    said
}

#[test]
fn a_pose_without_bones_to_move_is_said_once_and_the_cloud_drawn() {
    let id = pack(wall(20, 0.4, RED), &SplatExtras3d::default());
    let wanted = "render: splat cloud 0 was packed without a skin, so a pose does not move it";
    assert_eq!(said(id), [wanted]);
    drawn_at_rest(id);
}

#[test]
fn bones_that_a_pack_has_wrong_are_named_and_the_cloud_drawn() {
    let id = raw_pack(damaged());
    let said = said(id);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("splat bones version"), "{said:?}");
    drawn_at_rest(id);
    assert!(self::said(patch()).is_empty());
}

fn drawn_at_rest(id: SplatCloud3dId) {
    let mut list = seen_from(at(0, 0, 0), flat());
    let item = live(id, at(0, 0, -300), None);
    push(&mut list, 1, item, &[moved(way(0, 100, 0))], false);
    let image = picture(&mut Capturer::new().unwrap(), &list);
    assert_eq!(
        [image.pixel(80, 80)[0] > 200, image.pixel(80, 40)[0] > 200],
        [true, false]
    );
}

/// A pack whose bones are of a version that there is not, with sound checksums.
fn damaged() -> Vec<u8> {
    let good = patch();
    let view = L3dView::parse(good.pack.blobs[0]).unwrap();
    let raw = |tag| view.chunk_bytes(tag).unwrap().into_owned();
    let (splats, mut bones) = (raw(*b"SPLT"), raw(*b"SPLB"));
    bones[0] = 9;
    let chunk = |tag, raw| L3d2ChunkSpec {
        tag,
        codec: ChunkCodec::Deflate,
        align_log2: 0,
        flags: 0,
        raw,
    };
    let chunks = [chunk(*b"SPLT", &splats[..]), chunk(*b"SPLB", &bones[..])];
    write_l3d2_container(&L3d2Header::default(), &chunks).unwrap()
}
