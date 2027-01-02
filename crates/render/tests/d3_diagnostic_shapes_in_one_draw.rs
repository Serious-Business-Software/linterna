//! Shapes of one kind that come after each other take one draw in a diagnostic picture. A device that cannot do so takes a
//! draw for each of them, and gives the same picture.

mod support {
    pub mod crowd;
}

use fixed::{Angle, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{Camera3d, DrawItem3d, DrawList3d, Material3d, Pose3d, Primitive3d};
use game::render::Viewport;
use game::{Color, DrawList};
use render::capture::{CapturePass3d, Capturer};
use render::gpu::{Gpu, web_limits};
use support::crowd::{Actor, Body, SIZE, push, sheet, stage, v};

/// The same graphics card with the limits of WebGL2.
fn separate() -> Capturer {
    let gpu = Gpu::new_headless().unwrap();
    let wanted = wgpu::DeviceDescriptor {
        required_limits: web_limits(&gpu.device.limits()),
        ..Default::default()
    };
    let (device, queue) = pollster::block_on(gpu.adapter.request_device(&wanted)).unwrap();
    Capturer::with_gpu(Gpu {
        device,
        queue,
        ..gpu
    })
}

/// The `i`th place of a grid 30 wide, each with another turn and size.
fn shape(i: i32, shape: Primitive3d, double_sided: bool) -> DrawItem3d {
    let turn = QuatFx::from_axis_angle(v(3, 5, 2), Angle::from_degrees(i * 37 % 360));
    DrawItem3d::Primitive {
        pose: Pose3d {
            pos: WorldPos3::ORIGIN.offset(v(i % 30 * 5 - 72, 45 - i / 30 * 9, i % 7)),
            rot: turn,
        },
        scale: v(2 + i % 3, 2 + i % 4, 2 + i % 5),
        shape,
        material: Material3d {
            double_sided,
            ..Material3d::pbr(Color::White)
        },
        cast_shadows: false,
    }
}

/// Whether two depth pictures agree. The two shaders may round a corner in another way, which shows where a side is seen
/// nearly from its edge. Most pixels are within 4 steps of a 16 millionth of the range of the camera.
fn same_depth(a: &[u8], b: &[u8]) -> bool {
    let depth = |p: &[u8]| u32::from_be_bytes([p[3], p[0], p[1], p[2]]);
    let both = a.chunks_exact(4).zip(b.chunks_exact(4));
    let apart = both.filter(|(a, b)| depth(a).abs_diff(depth(b)) > 4);
    apart.count() * 500 < a.len() / 4
}

/// Checks that every kind of picture is the same on both devices. Gives the draws of shapes for the faces and for the edges
/// of a wireframe, which has both.
fn draws(list: &DrawList3d) -> [[u32; 2]; 2] {
    use CapturePass3d::{Clusters, Depth, DetailLevels, ObjectId, Wireframe, WorldNormal};
    let passes = [
        Depth,
        WorldNormal,
        ObjectId,
        Clusters,
        DetailLevels,
        Wireframe,
    ];
    let drawn = [Capturer::new().unwrap(), separate()].map(|mut cap| {
        passes.map(|pass| {
            let image = cap.capture_pass_3d(list, &DrawList::default(), SIZE, pass);
            let count = cap.composer().d3().view_stats().shape_draws;
            (image.unwrap().pixels, count)
        })
    });
    for (i, pass) in passes.iter().enumerate() {
        let [a, b] = [0, 1].map(|d| &drawn[d][i].0);
        if *pass == Depth {
            assert!(same_depth(a, b));
        } else {
            assert!(a == b, "{pass:?}");
        }
    }
    drawn.map(|d| {
        let faces = [0, 1, 2, 3, 4].map(|i| d[i].1);
        assert_eq!(faces, [faces[0]; 5]);
        [d[0].1, d[5].1 - d[0].1]
    })
}

#[test]
fn many_boxes_take_one_draw() {
    let mut list = stage();
    for i in 0..300 {
        list.push(10 + i as u32, shape(i, Primitive3d::Box, false));
    }
    // With the wall, which is a box too.
    assert_eq!(draws(&list), [[1, 1], [301, 301]]);
}

/// Every box has its own number, and of two in one place the first is seen.
#[test]
fn each_box_keeps_its_number() {
    let mut list = stage();
    for i in 0..10 {
        for id in [100 + i, 200 + i] {
            let pos = v(i as i32 * 12 - 54, 0, 0);
            let item = DrawItem3d::Primitive {
                pose: Pose3d {
                    pos: WorldPos3::ORIGIN.offset(pos),
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::ONE,
                shape: Primitive3d::Box,
                material: Material3d::pbr(Color::White),
                cast_shadows: false,
            };
            list.push(id, item);
        }
    }
    let ids = [Capturer::new().unwrap(), separate()]
        .map(|mut cap| cap.capture_ids_3d(&list, SIZE).unwrap().ids);
    assert!(ids[0] == ids[1]);
    let row = &ids[0][(SIZE[0] * SIZE[1] / 2) as usize..][..SIZE[0] as usize];
    let mut row: Vec<u32> = row.iter().flatten().copied().collect();
    row.dedup();
    row.retain(|&id| id != 2);
    assert_eq!(row, (100..110).collect::<Vec<_>>());
}

/// The sides matter for the faces but not for the edges. A figure between two boxes has its numbers between theirs.
#[test]
fn a_run_ends_where_the_kind_changes() {
    use Primitive3d::{Box, Cone, Sphere};
    let mut list = stage();
    let kinds = [
        (Box, false),
        (Box, true),
        (Box, true),
        (Sphere, true),
        (Sphere, true),
        (Cone, false),
        (Cone, true),
        (Box, false),
    ];
    for (i, (kind, both)) in (0..).zip(kinds) {
        list.push(500 + i as u32, shape(i * 3, kind, both));
    }
    // Box, two boxes, two spheres, cone, cone, box.
    assert_eq!(draws(&list), [[6, 4], [9, 9]]);
    let figure = Actor::new(Body::Made(sheet(12, 0)), 1, [0, 0, 20]);
    push(&mut list, &[figure], true);
    for i in 30..34 {
        list.push(600 + i as u32, shape(i, Box, false));
    }
    assert_eq!(draws(&list), [[7, 5], [13, 13]]);
}

#[test]
fn each_camera_has_its_own_run() {
    let mut list = stage();
    for i in 0..90 {
        list.push(10 + i as u32, shape(i, Primitive3d::Box, false));
    }
    let mut first = list.cameras()[0];
    let eye = WorldPos3::ORIGIN.offset(v(30, 20, 100));
    let mut other = Camera3d::look_at(eye, WorldPos3::ORIGIN, Vec3Fx::Y, first.projection);
    (first.viewport, other.viewport) = (Viewport::LEFT_HALF, Viewport::RIGHT_HALF);
    list.set_camera(first);
    list.add_camera(other);
    let [[faces, edges], [all, _]] = draws(&list);
    // What a camera does not see has no number, so the run goes on past it.
    assert_eq!([faces, edges], [2, 2]);
    assert!(all > 60, "{all}");
}

/// A shape by itself has the same numbers as a mesh, and one in a run rounds its corners in another way at most.
#[test]
fn a_run_moves_nothing() {
    let mut cap = Capturer::new().unwrap();
    let mut depth = |list: &DrawList3d| cap.capture_depth_3d(list, SIZE).unwrap().depth_metres;
    let mut together = stage();
    for i in 0..120 {
        together.push(10 + i as u32, shape(i, Primitive3d::Box, false));
    }
    let together = depth(&together);
    let mut nearest = depth(&stage());
    for i in 0..120 {
        let mut alone = DrawList3d::new();
        alone.set_camera(stage().cameras()[0]);
        alone.push(1, shape(i, Primitive3d::Box, false));
        let alone = depth(&alone);
        nearest
            .iter_mut()
            .zip(&alone)
            .for_each(|(n, a)| *n = n.min(*a));
    }
    let off = |limit: f32| {
        let both = together.iter().zip(&nearest);
        both.filter(|(a, b)| (*a - *b).abs() > limit).count()
    };
    assert!(off(0.0001) < 20, "{}", off(0.0001));
    assert!(off(0.01) < 3, "{}", off(0.01));
}
