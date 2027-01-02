//! Release benchmark for skeletal frame preparation and synchronized offscreen rendering.
use fixed::{Affine3, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::{Color, DrawList, d3::*};
use render::capture::Capturer;
use render_core::{frame3d::build_frame_3d, view3d::PosedBounds};
use std::{hint::black_box, time::Instant};

const SIDE: u32 = 96;
const BONES: u32 = 64;
const SIZE: [u32; 2] = [720, 720];

// A dense indexed surface with four influences per vertex. Geometry is shared across the crowd.
fn surface() -> (RiggedMesh3d, PosedBounds) {
    let mut data = MeshData3d::default();
    let mut skin = Vec::new();
    let mut points = Vec::new();
    for y in 0..SIDE {
        for x in 0..SIDE {
            let i = y * SIDE + x;
            let p = Vec3Fx::new(
                Fx::ratio(x as i32 - 48, 56),
                Fx::ratio(y as i32 - 48, 56),
                Fx::ratio(((x * y) % 7) as i32, 500),
            );
            data.positions.push(p);
            data.normals.push(Vec3Fx::Z);
            let joints = [0, 1, 2, 3].map(|k| ((y * BONES / SIDE + k) % BONES) as u16);
            skin.push(SkinWeights3d {
                joints,
                weights: [Fx::ratio(1, 4); 4],
            });
            points.push((
                [p.x, p.y, p.z].map(|v| v.0 as f32 / 65536.),
                joints.map(|j| j as u8),
                [0.25; 4],
            ));
            if x > 0 && y > 0 {
                data.indices
                    .extend([i - SIDE - 1, i - SIDE, i, i, i - 1, i - SIDE - 1]);
            }
        }
    }
    (
        RiggedMesh3d::new(GeneratedMesh3d::new(data).unwrap(), skin).unwrap(),
        PosedBounds::new(points),
    )
}

fn scene(mesh: &RiggedMesh3d, width: u32, poses: u32, tick: u32) -> DrawList3d {
    grid(mesh, width, width * width, poses, tick, false)
}
fn grid(
    mesh: &RiggedMesh3d,
    width: u32,
    count: u32,
    poses: u32,
    tick: u32,
    hidden: bool,
) -> DrawList3d {
    let mut list = DrawList3d::new();
    let origin = WorldPos3::ORIGIN;
    list.set_camera(Camera3d::look_at(
        origin.offset(Vec3Fx::Z * Fx::from_int(5)),
        origin,
        Vec3Fx::Y,
        Projection3d::Orthographic {
            half_height: Fx::from_int(width as i32),
            near: Fx::ONE,
            far: Fx::from_int(10),
        },
    ));
    let slices: Vec<_> = (0..poses)
        .map(|id| {
            let bones: Vec<_> = (0..BONES)
                .map(|b| {
                    let dx = Fx((((id * 317 + b * 193 + tick * 701) % 8192) as i32) - 4096);
                    Affine3::from_trs(Vec3Fx::X * dx, QuatFx::IDENTITY, Vec3Fx::ONE)
                })
                .collect();
            list.alloc_skin_pose(&bones)
        })
        .collect();
    for id in 0..count {
        let coord = |n: u32| Fx::from_int((2 * n + 1) as i32 - width as i32);
        let pos = origin.offset(Vec3Fx::new(
            coord(id % width) + if hidden { Fx::from_int(512) } else { Fx::ZERO },
            coord(id / width),
            Fx::ZERO,
        ));
        list.push(
            id,
            DrawItem3d::RiggedMesh {
                pose: Pose3d {
                    pos,
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::ONE,
                mesh: mesh.clone(),
                skin_pose: slices[(id % poses) as usize],
                material: Material3d::pbr(Color::White),
                textures: None,
                cast_shadows: false,
            },
        );
    }
    list
}

fn measure(name: &str, count: u32, poses: u32, n: usize, mut run: impl FnMut(usize)) {
    let mut samples = Vec::new();
    for i in 0..n + 8 {
        let start = Instant::now();
        run(i);
        let us = start.elapsed().as_secs_f64() * 1e6;
        if i >= 8 {
            samples.push(us);
        }
    }
    samples.sort_by(f64::total_cmp);
    println!(
        "{name},{count},{poses},{:.2},{:.2}",
        samples[n / 2],
        samples[(95 * n).div_ceil(100) - 1]
    );
}

pub fn main() {
    run(None);
}

/// An external profiler can supply a cumulative allocation count.
pub fn run(_counter: Option<fn() -> usize>) {
    if std::env::args().any(|s| s == "--primitives") {
        primitives();
        return;
    }
    let (mesh, bounds) = surface();
    #[cfg(feature = "crowd-profile")]
    if std::env::args().any(|s| s == "--readback") {
        readback_bench(&mesh);
        return;
    }
    #[cfg(feature = "crowd-profile")]
    if std::env::args().any(|s| s == "--profile" || s == "--tail") {
        profile(&mesh, _counter);
        return;
    }
    #[cfg(not(feature = "crowd-profile"))]
    assert!(
        !std::env::args().any(|s| s == "--profile" || s == "--tail"),
        "enable crowd-profile"
    );
    if std::env::args().any(|s| s == "--quality") {
        compare_levels(&mesh);
        return;
    }
    println!("stage,instances,poses,median_us,p95_us");
    let cpu = std::env::args().any(|s| s == "--cpu");
    let mut cap = (!cpu).then(|| Capturer::new().unwrap());
    if let Some(cap) = &mut cap {
        cap.composer()
            .d3_mut()
            .set_skin_instancing(!std::env::args().any(|s| s == "--separate"));
    }
    if let Some(cap) = &mut cap
        && std::env::args().any(|s| s == "--lod")
    {
        let start = Instant::now();
        let levels = devtools::models3d_lod::rigged_lods(&mesh, &[0.5, 0.25, 0.125]);
        eprintln!(
            "bake {:?} levels {:?}",
            start.elapsed(),
            levels
                .iter()
                .map(|(d, ix)| (d.0 as f64 / 65536., ix.len() / 3))
                .collect::<Vec<_>>()
        );
        cap.composer()
            .d3_mut()
            .set_rigged_lods(&mesh, levels)
            .unwrap();
    }
    let overlay = DrawList::default();
    for width in [8, 16, 32, 64] {
        let count = width * width;
        for poses in [count, 8] {
            let a = scene(&mesh, width, poses, 0);
            let b = scene(&mesh, width, poses, 1);
            let frame = build_frame_3d(&a, &b, 0.5, 1.).unwrap();
            assert_eq!(frame.opaque_draws.len(), count as usize);
            measure("prepare", count, poses, 101, |_| {
                black_box(build_frame_3d(&a, &b, 0.5, 1.).unwrap());
            });
            if poses == count {
                measure("bounds", count, poses, 101, |_| {
                    for pal in &frame.skin_palettes {
                        black_box(bounds.posed(|j| pal[j as usize], [0.; 3]));
                    }
                });
            }
            if width <= 32
                && let Some(cap) = &mut cap
            {
                let mut hashes = [0u64; 2];
                for (i, list) in [&a, &b].into_iter().enumerate() {
                    let img = cap.capture_3d(list, &overlay, SIZE).unwrap();
                    hashes[i] = img
                        .pixels
                        .iter()
                        .fold(0u64, |h, &v| h.wrapping_mul(31).wrapping_add(u64::from(v)));
                }
                assert_ne!(hashes[0], hashes[1], "no visible deformation");
                let stats = cap.composer().d3().view_stats();
                eprintln!(
                    "{count}/{poses} {hashes:x?} draws={} triangles={}",
                    stats.draws, stats.triangles
                );
                measure("capture", count, poses, 41, |i| {
                    black_box(cap.capture_3d([&a, &b][i % 2], &overlay, SIZE).unwrap());
                });
            }
        }
    }
}

#[test]
fn instancing_matches_separate_draws_across_material_and_buffer_changes() {
    let (mesh, _) = surface();
    let mut cap = Capturer::new().unwrap();
    for (width, lit) in [(4, false), (16, true), (8, false)] {
        let mut list = scene(&mesh, width, width * width, 1);
        if lit {
            list.set_lighting(Lighting3d::default());
        }
        // A different material splits the runs. Repeated geometry after it starts
        // with a nonzero first instance and uses different normal transforms.
        let mut extra = list.items()[0].2.clone();
        if let DrawItem3d::RiggedMesh {
            material,
            pose,
            scale,
            ..
        } = &mut extra
        {
            *material = Material3d::pbr(Color::Red);
            pose.pos = pose.pos.offset(Vec3Fx::Z * Fx::ONE);
            *scale = Vec3Fx::new(Fx::ratio(1, 2), Fx::ONE, Fx::ONE);
        }
        list.push(9001, extra.clone());
        if let DrawItem3d::RiggedMesh { pose, .. } = &mut extra {
            pose.pos = pose.pos.offset(Vec3Fx::X * Fx::from_int(2));
        }
        list.push(9002, extra);
        let mut capture = |enabled| {
            cap.composer().d3_mut().set_skin_instancing(enabled);
            let image = cap
                .capture_3d(&list, &DrawList::default(), [256, 256])
                .unwrap();
            (image.pixels, cap.composer().d3().view_stats())
        };
        let (a, before) = capture(false);
        let (b, after) = capture(true);
        assert!(a == b);
        assert_eq!(before.triangles, after.triangles);
        assert_eq!(before.draws, width * width + 2);
        let storage = cap
            .composer()
            .d3()
            .skin_pipelines()
            .unwrap()
            .skin_buf
            .usage()
            .contains(wgpu::BufferUsages::STORAGE);
        assert_eq!(after.draws, if storage { 2 } else { before.draws });
    }
}

// Compare synchronized animated frames, including a tilted view with depth variation.
fn compare_levels(mesh: &RiggedMesh3d) {
    let levels = devtools::models3d_lod::rigged_lods(mesh, &[0.5, 0.25, 0.125]);
    let mut full = Capturer::new().unwrap();
    let mut reduced = Capturer::new().unwrap();
    reduced
        .composer()
        .d3_mut()
        .set_rigged_lods(mesh, levels)
        .unwrap();
    println!("width,poses,angle,tick,triangles,changed_pixels,mae_rgb,max_channel_delta");
    for width in [2, 8, 16, 32] {
        for poses in [width * width, if width == 2 { 1 } else { 8 }] {
            for angle in [0, 35] {
                for tick in 0..8 {
                    let mut list = scene(mesh, width, poses, tick);
                    if angle != 0 {
                        let mut camera = list.cameras()[0];
                        camera.orientation =
                            QuatFx::from_axis_angle(Vec3Fx::Y, fixed::Angle::from_degrees(angle));
                        camera.eye = WorldPos3::ORIGIN
                            .offset(camera.orientation.rotate(Vec3Fx::Z * Fx::from_int(64)));
                        camera.projection = Projection3d::Orthographic {
                            half_height: Fx::from_int(width as i32),
                            near: Fx::ONE,
                            far: Fx::from_int(128),
                        };
                        list.set_camera(camera);
                    }
                    let render = |cap: &mut Capturer| {
                        cap.capture_3d(&list, &DrawList::default(), SIZE)
                            .unwrap()
                            .pixels
                    };
                    let (a, b) = (render(&mut full), render(&mut reduced));
                    let mut changed = 0;
                    let mut sum = 0u64;
                    let mut peak = 0;
                    for (a, b) in a.chunks_exact(4).zip(b.chunks_exact(4)) {
                        changed += usize::from(a != b);
                        for k in 0..3 {
                            let delta = a[k].abs_diff(b[k]);
                            peak = peak.max(delta);
                            sum += u64::from(delta);
                        }
                    }
                    let mae = sum as f64 / (3. * f64::from(SIZE[0] * SIZE[1]));
                    let stats = reduced.composer().d3().view_stats();
                    println!(
                        "{width},{poses},{angle},{tick},{},{changed},{mae:.7},{peak}",
                        stats.triangles
                    );
                    if width == 2 {
                        assert_eq!(changed, 0);
                    }
                }
            }
        }
    }
}

#[test]
fn rigged_bake_preserves_open_edges_and_distinct_weights() {
    let (mesh, _) = surface();
    let bake = |m: &RiggedMesh3d| devtools::models3d_lod::rigged_lods(m, &[0.5, 0.25]);
    let levels = bake(&mesh);
    assert_eq!(levels.len(), 2);
    for (_, indices) in levels {
        let mut used = vec![false; (SIDE * SIDE) as usize];
        for i in indices {
            used[i as usize] = true;
        }
        for i in 0..SIDE {
            for vertex in [i, SIDE * (SIDE - 1) + i, i * SIDE, i * SIDE + SIDE - 1] {
                assert!(used[vertex as usize]);
            }
        }
    }
    let weights = (1..=SIDE * SIDE)
        .map(|i| SkinWeights3d::between(0, 1, Fx(i as i32)))
        .collect();
    let unique = RiggedMesh3d::new(mesh.mesh().clone(), weights).unwrap();
    assert!(bake(&unique).is_empty());
}

#[test]
fn rigged_levels_follow_screen_size_and_survive_invalid_replacement() {
    let (mesh, _) = surface();
    let levels = devtools::models3d_lod::rigged_lods(&mesh, &[0.5]);
    let list = scene(&mesh, 2, 4, 0);
    let full = mesh.mesh().data().indices.len() as u64 * 4 / 3;
    let reduced = levels[0].1.len() as u64 * 4 / 3;
    let mut cap = Capturer::new().unwrap();
    let count = |cap: &mut Capturer, size| {
        cap.capture_3d(&list, &DrawList::default(), size).unwrap();
        cap.composer().d3().view_stats().triangles
    };
    assert_eq!(count(&mut cap, [64; 2]), full);
    cap.composer()
        .d3_mut()
        .set_rigged_lods(&mesh, levels)
        .unwrap();
    assert_eq!(count(&mut cap, SIZE), full);
    assert_eq!(count(&mut cap, [64; 2]), reduced);
    for invalid in [vec![], vec![0, 1], vec![0, 1, SIDE * SIDE]] {
        assert!(
            cap.composer()
                .d3_mut()
                .set_rigged_lods(&mesh, vec![(Fx::ONE, invalid)])
                .is_err()
        );
    }
    assert_eq!(count(&mut cap, [64; 2]), reduced);
    cap.composer()
        .d3_mut()
        .set_rigged_lods(&mesh, vec![])
        .unwrap();
    assert_eq!(count(&mut cap, [64; 2]), full);
}

#[cfg(feature = "crowd-profile")]
fn profile(mesh: &RiggedMesh3d, counter: Option<fn() -> usize>) {
    use render::crowd_profile::{BREAKS, take};
    use serde_json::json;
    let mut cap = Capturer::new().unwrap();
    cap.composer()
        .d3_mut()
        .set_rigged_lods(
            mesh,
            devtools::models3d_lod::rigged_lods(mesh, &[0.5, 0.25, 0.125]),
        )
        .unwrap();
    let overlay = DrawList::default();
    let tail = std::env::args().any(|s| s == "--tail");
    let (warm, samples) = if tail { (24, 401) } else { (8, 41) };
    for count in [100u32, 500, 1000, 5000, 10000] {
        for (hidden, poses) in [(true, 8), (false, 8), (true, count)] {
            if tail
                && !matches!(
                    (count, hidden, poses),
                    (1000, true, 1000) | (10000, true, 8) | (1000, false, 8)
                )
            {
                continue;
            }
            let lists =
                [0, 1].map(|i| grid(mesh, (count - 1).isqrt() + 1, count, poses, i, hidden));
            let mut times = Vec::new();
            let mut hashes = [0; 2];
            let mut c = take();
            for i in 0..warm + samples {
                take();
                let before = counter.map(|read| read());
                let t = Instant::now();
                let image = cap.capture_3d(&lists[i % 2], &overlay, SIZE).unwrap();
                let us = t.elapsed().as_secs_f64() * 1e6;
                let allocations = counter.zip(before).map(|(read, start)| read() - start);
                c = take();
                if i < 2 {
                    hashes[i] = image
                        .pixels
                        .iter()
                        .fold(0u64, |a, &b| a.wrapping_mul(31).wrapping_add(b.into()));
                }
                if i >= warm {
                    times.push([
                        us,
                        c.pack_us,
                        c.wait_us,
                        allocations.map_or(f64::NAN, |n| n as f64),
                    ]);
                }
            }
            if tail {
                for (i, [total, pack, wait, allocs]) in times.iter().enumerate() {
                    eprintln!("{count},{poses},{i},{total:.3},{pack:.3},{wait:.3},{allocs}");
                }
            }
            let mut metric = |k: usize, p: usize| {
                times.sort_unstable_by(|a, b| a[k].total_cmp(&b[k]));
                times[(times.len() * p).div_ceil(100) - 1][k]
            };
            let stats = cap.composer().d3().view_stats();
            let breaks: std::collections::BTreeMap<_, _> =
                BREAKS.into_iter().zip(c.breaks).collect();
            let scene = format!(
                "{}-{count}-{poses}",
                if hidden { "hidden" } else { "visible" }
            );
            let mut row = json!({
            "scene":scene,"samples":samples,"warmups":warm,"actors":count,"poses":poses,"bones":poses*BONES,"changed":count,
            "visible":stats.parts-stats.hidden,"width":SIZE[0],"height":SIZE[1],"image":hashes,
            "draws":stats.draws,"triangles":stats.triangles,"upload_bytes":c.upload_bytes,
            "evaluations":c.evaluations,"transforms":c.transforms,"prepared_hidden":c.prepared_hidden,
            "hits":c.hits,"misses":c.evaluations,"evictions":c.evictions,"breaks":breaks,
            "p50_us":metric(0,50),"p95_us":metric(0,95),"p99_us":metric(0,99),
            "pack_us":metric(1,50),"wait_us":metric(2,50)
            });
            if counter.is_some() {
                row["allocations"] = json!(metric(3, 50));
            }
            println!("{row}");
        }
    }
}

#[test]
#[cfg(feature = "crowd-profile")]
fn shared_hidden_pose_work_is_bounded() {
    let (mesh, _) = surface();
    let mut cap = Capturer::new().unwrap();
    let list = grid(&mesh, 10, 100, 8, 0, true);
    render::crowd_profile::take();
    cap.capture_3d(&list, &DrawList::default(), SIZE).unwrap();
    let c = render::crowd_profile::take();
    assert_eq!(cap.composer().d3().view_stats().draws, 0);
    assert_eq!(c.evaluations, 8);
}

#[test]
fn hidden_pose_promotes_to_visible_without_changing_pixels() {
    let (mesh, _) = surface();
    let mut cap = Capturer::new().unwrap();
    let mut list = scene(&mesh, 10, 8, 1);
    let mut camera = list.cameras()[0];
    camera.eye = camera.eye.offset(Vec3Fx::Y * Fx::from_int(10));
    list.set_camera(camera);
    let image = cap.capture_3d(&list, &DrawList::default(), SIZE).unwrap();
    let stats = cap.composer().d3().view_stats();
    assert!(stats.hidden > 8 && stats.hidden < stats.parts);
    cap.composer().d3_mut().draw_unseen(true);
    let all = cap.capture_3d(&list, &DrawList::default(), SIZE).unwrap();
    assert!(image.pixels == all.pixels);
}

fn primitives() {
    use render::capture::CapturePass3d;
    let mut cap = Capturer::new().unwrap();
    let overlay = DrawList::default();
    for mixed in [false, true] {
        let mut list = DrawList3d::new();
        list.set_camera(Camera3d::look_at(
            WorldPos3::ORIGIN.offset(Vec3Fx::Z * Fx::from_int(5)),
            WorldPos3::ORIGIN,
            Vec3Fx::Y,
            Projection3d::Orthographic {
                half_height: Fx::from_int(64),
                near: Fx::ONE,
                far: Fx::from_int(10),
            },
        ));
        for i in 0..4096 {
            let axis = |j: i32| Fx::from_int(j * 2 - 63);
            let mut material = Material3d::pbr(if i % 3 == 0 { Color::Red } else { Color::White });
            material.double_sided = mixed && i % 4 < 2;
            list.push(
                i as u32,
                DrawItem3d::Primitive {
                    pose: Pose3d {
                        pos: WorldPos3::from_units(axis(i % 64), axis(i / 64), Fx::ZERO),
                        rot: QuatFx::IDENTITY,
                    },
                    scale: Vec3Fx::ONE,
                    shape: if mixed && i % 2 == 1 {
                        Primitive3d::Sphere
                    } else {
                        Primitive3d::Box
                    },
                    material,
                    cast_shadows: false,
                },
            );
        }
        for pass in [
            CapturePass3d::Color,
            CapturePass3d::ObjectId,
            CapturePass3d::Wireframe,
        ] {
            let mut capture = || cap.capture_pass_3d(&list, &overlay, SIZE, pass).unwrap();
            let hash = capture()
                .pixels
                .iter()
                .fold(0u64, |a, &b| a.wrapping_mul(31).wrapping_add(b.into()));
            let name = format!(
                "{pass:?}-{}-{hash:x}",
                if mixed { "mixed" } else { "boxes" }
            );
            measure(&name, 4096, 0, 41, |_| {
                black_box(capture());
            });
        }
    }
}

#[test]
#[cfg(feature = "crowd-profile")]
fn capture_reuses_target_and_handles_resize() {
    let (mesh, _) = surface();
    let mut cap = Capturer::new().unwrap();
    let overlay = DrawList::default();
    for (tick, (size, allocs)) in [
        ([127, 95], 1),
        ([127, 95], 0),
        ([128, 96], 1),
        ([127, 95], 1),
    ]
    .into_iter()
    .enumerate()
    {
        let list = scene(&mesh, 2, 4, tick as u32);
        render::crowd_profile::take();
        let frame = cap.capture_3d(&list, &overlay, size).unwrap();
        assert_eq!(render::crowd_profile::take().capture_targets, allocs);
        let expected = Capturer::new()
            .unwrap()
            .capture_3d(&list, &overlay, size)
            .unwrap();
        assert!(frame.pixels == expected.pixels);
    }
}

#[test]
fn shared_pose_keeps_per_actor_detail() {
    let (mesh, _) = surface();
    let mut cap = Capturer::new().unwrap();
    let levels = devtools::models3d_lod::rigged_lods(&mesh, &[0.5]);
    let coarse = levels[0].1.len() as u64 / 3;
    let full = mesh.mesh().data().indices.len() as u64 / 3;
    cap.composer()
        .d3_mut()
        .set_rigged_lods(&mesh, levels)
        .unwrap();
    let mut list = grid(&mesh, 8, 1, 1, 0, false);
    let mut large = list.items()[0].2.clone();
    if let DrawItem3d::RiggedMesh { pose, scale, .. } = &mut large {
        pose.pos = WorldPos3::ORIGIN;
        *scale = Vec3Fx::ONE * Fx::from_int(4);
    }
    list.push(1, large);
    cap.capture_3d(&list, &DrawList::default(), SIZE).unwrap();
    assert_eq!(cap.composer().d3().view_stats().triangles, full + coarse);
}

#[test]
fn invalid_bone_never_shrinks_bounds() {
    let (_, bounds) = surface();
    let result = bounds.posed(
        |joint| {
            let mut matrix = [[0.; 4]; 3];
            if joint == 5 {
                matrix[0][3] = f32::NAN;
            }
            matrix
        },
        [0.; 3],
    );
    assert_eq!(result, render_core::view3d::Box3::EVERYWHERE);
}

#[test]
#[cfg(feature = "crowd-profile")]
fn far_independent_rigs_skip_skin_preparation() {
    let (mesh, _) = surface();
    let mut cap = Capturer::new().unwrap();
    let list = grid(&mesh, 10, 100, 100, 0, true);
    render::crowd_profile::take();
    cap.capture_3d(&list, &DrawList::default(), SIZE).unwrap();
    assert_eq!(render::crowd_profile::take().evaluations, 0);
    assert_eq!(cap.composer().d3().view_stats().hidden, 100);
}

#[test]
fn translated_bones_can_bring_an_offscreen_actor_into_view() {
    let (mesh, _) = surface();
    let mut list = grid(&mesh, 2, 0, 1, 0, false);
    let mut item = grid(&mesh, 2, 1, 1, 0, true).items()[0].2.clone();
    let translated = Affine3::from_trs(
        Vec3Fx::X * Fx::from_int(-512),
        QuatFx::IDENTITY,
        Vec3Fx::ONE,
    );
    if let DrawItem3d::RiggedMesh { skin_pose, .. } = &mut item {
        *skin_pose = list.alloc_skin_pose(&[translated; BONES as usize]);
    }
    list.push(1, item);
    let mut cap = Capturer::new().unwrap();
    let a = cap.capture_3d(&list, &DrawList::default(), SIZE).unwrap();
    assert_eq!(cap.composer().d3().view_stats().draws, 1);
    cap.composer().d3_mut().draw_unseen(true);
    let b = cap.capture_3d(&list, &DrawList::default(), SIZE).unwrap();
    assert!(a.pixels == b.pixels);
}

#[cfg(feature = "crowd-profile")]
#[test]
fn diagnostic_ids_are_distinct_in_one_run() {
    let (mesh, _) = surface();
    let mut list = grid(&mesh, 2, 0, 1, 0, false);
    for i in 0..2 {
        list.push(
            42 + i,
            DrawItem3d::Primitive {
                pose: Pose3d {
                    pos: WorldPos3::ORIGIN.offset(Vec3Fx::X * Fx::from_int(2 * i as i32 - 1)),
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::ONE,
                shape: Primitive3d::Box,
                material: Material3d::pbr(Color::White),
                cast_shadows: false,
            },
        );
    }
    let mut cap = Capturer::new().unwrap();
    render::crowd_profile::take();
    let ids = cap.capture_ids_3d(&list, [128, 128]).unwrap();
    assert_eq!(ids.ids[64 * 128 + 32], Some(42));
    assert_eq!(ids.ids[64 * 128 + 96], Some(43));
    assert_eq!(render::crowd_profile::take().diagnostic_instances, 2);
}

#[test]
#[cfg(feature = "crowd-profile")]
fn shared_hidden_reuses_bounds_before_preparation() {
    let (mesh, _) = surface();
    let list = grid(&mesh, 32, 1024, 8, 0, true);
    let mut cap = Capturer::new().unwrap();
    render::crowd_profile::take();
    cap.capture_3d(&list, &DrawList::default(), SIZE).unwrap();
    let stats = render::crowd_profile::take();
    assert_eq!(stats.prepared_hidden, 8);
    assert_eq!(stats.hits, 1016);
    assert_eq!(cap.composer().d3().view_stats().hidden, 1024);
}

#[cfg(any(test, feature = "crowd-profile"))]
fn sequence_frames<'a>(
    lists: &'a [DrawList3d; 2],
    overlay: &'a DrawList,
    plan: &'a game::render::RenderPlan,
    count: usize,
) -> Vec<render_core::game_frame::GameFrame<'a>> {
    let view = game::View {
        center: fixed::WorldPos::default(),
        half_height: Fx::from_int(10),
    };
    (0..count)
        .map(|i| {
            render_core::game_frame::GameFrame::still_3d(
                overlay,
                &lists[i % 2],
                plan,
                view,
                None,
                255,
                0,
                60,
            )
        })
        .collect()
}

#[test]
fn sequence_preserves_frame_order_and_padding() {
    let (mesh, _) = surface();
    let lists = [false, true].map(|hidden| grid(&mesh, 4, 16, 8, 0, hidden));
    let mut cap = Capturer::new().unwrap();
    let overlay = DrawList::default();
    let plan = game::render::RenderPlan::default();
    let frames = sequence_frames(&lists, &overlay, &plan, 5);
    let size = [137, 101];
    let expected = [0, 1].map(|i| cap.capture_frame(&frames[i], size).unwrap().0.pixels);
    assert!(expected[0] != expected[1]);
    for n in [0, 1, 2, 5] {
        let mut delivered = 0;
        cap.capture_frames(&frames[..n], size, |image, _| {
            assert!(image.pixels == expected[delivered % 2]);
            delivered += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(delivered, n);
    }
    assert!(
        cap.capture_frames(&frames, size, |_, _| anyhow::bail!("stop"))
            .is_err()
    );
    assert!(cap.capture_frame(&frames[0], size).unwrap().0.pixels == expected[0]);
}

#[cfg(feature = "crowd-profile")]
fn readback_bench(mesh: &RiggedMesh3d) {
    use render::crowd_profile::take;
    let mut cap = Capturer::new().unwrap();
    let overlay = DrawList::default();
    let plan = game::render::RenderPlan::default();
    println!("actors,pair,mode,frames,elapsed_us,wait_us");
    for actors in [100, 1000] {
        let lists =
            [0, 1].map(|tick| grid(mesh, (actors - 1_u32).isqrt() + 1, actors, 8, tick, false));
        let frames = sequence_frames(&lists, &overlay, &plan, 121);
        let expected = [0, 1].map(|i| cap.capture_frame(&frames[i], SIZE).unwrap().0.pixels);
        let mut index = 0;
        cap.capture_frames(&frames[..12], SIZE, |image, _| {
            assert!(image.pixels == expected[index % 2]);
            index += 1;
            Ok(())
        })
        .unwrap();
        for pair in 1..=8 {
            for overlap in [pair % 2 == 0, pair % 2 != 0] {
                let mut count = 0;
                let mut consume = |image, _| {
                    black_box(image);
                    count += 1;
                    Ok(())
                };
                take();
                let start = Instant::now();
                if overlap {
                    cap.capture_frames(&frames, SIZE, &mut consume).unwrap();
                } else {
                    for frame in &frames {
                        let (image, report) = cap.capture_frame(frame, SIZE).unwrap();
                        consume(image, report).unwrap();
                    }
                }
                let elapsed = start.elapsed().as_secs_f64() * 1e6;
                let wait = take().wait_us;
                assert_eq!(count, frames.len());
                let mode = if overlap { "overlap" } else { "sync" };
                println!("{actors},{pair},{mode},{count},{elapsed:.3},{wait:.3}");
            }
        }
    }
}
