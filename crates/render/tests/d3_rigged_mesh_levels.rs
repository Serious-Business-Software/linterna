//! Levels of detail that a game gives for a rigged mesh: which of them an actor shows, and that a bad list changes nothing.

mod support {
    pub mod crowd;
}

use fixed::{Affine3, Fx, QuatFx, Vec3Fx};
use game::DrawList;
use game::d3::{DrawItem3d, GeneratedMesh3d, MeshData3d, RiggedMesh3d};
use game::render::Quality;
use render::capture::{CapturePass3d, Capturer};
use support::crowd::{Actor, Body, SIZE, draw, rows, scene, sheet, stage};

/// Distances in a picture of 720 lines.
const STARTS: [i32; 3] = [50, 100, 200];
const TRIANGLES: [u64; 4] = [128, 32, 8, 2];

/// The sheet with its 9 by 9 positions joined by squares of 1, 2, 4 or 8 steps.
fn squares(step: u32) -> Vec<u32> {
    let places = (0..8 / step).flat_map(|y| (0..8 / step).map(move |x| (y * 9 + x) * step));
    let (right, up) = (step, 9 * step);
    let square = |i: u32| [i, i + right, i + right + up, i + right + up, i + up, i];
    places.flat_map(square).collect()
}

fn levels() -> Vec<(Fx, Vec<u32>)> {
    let lists = [2, 4, 8].map(squares);
    STARTS.map(Fx::from_int).into_iter().zip(lists).collect()
}

fn give(
    cap: &mut Capturer,
    mesh: &RiggedMesh3d,
    levels: Vec<(Fx, Vec<u32>)>,
) -> Result<(), String> {
    let d3 = cap.composer().d3_mut();
    d3.set_rigged_lods(mesh, levels).map_err(|e| e.to_string())
}

fn scaled(mesh: &RiggedMesh3d, pose: usize, hundredths: i32) -> Actor {
    let mut actor = Actor::new(Body::Made(mesh.clone()), pose, [0; 3]);
    actor.scale = Vec3Fx::splat(Fx::ratio(hundredths, 100));
    actor
}

/// The triangles of the actors, without the 12 of the wall.
fn triangles(cap: &mut Capturer, actors: &[Actor], shared: bool) -> u64 {
    draw(cap, &scene(actors, shared)).1.triangles - 12
}

/// The level for an actor in the middle with bones that only turn, by the rule in the description of `set_rigged_lods`:
/// 12 units away, in a picture of 128 lines and 50 degrees.
fn expected(hundredths: i32, share: f32) -> u64 {
    let away = 12.0 * 720.0 / (64.0 / 25f32.to_radians().tan()) / (hundredths as f32 / 100.0);
    let passed = STARTS.iter().filter(|&&s| away >= s as f32 * share);
    TRIANGLES[passed.count()]
}

#[test]
fn an_actor_shows_the_level_for_its_size() {
    let mesh = sheet(12, 0);
    let all = [300, 200, 90, 50, 40, 25, 10];
    for (quality, share) in [(Quality::Full, 1.0), (Quality::Reduced, 0.6)] {
        let mut cap = Capturer::with_shaders(&[], Some(quality)).unwrap();
        assert_eq!(triangles(&mut cap, &[scaled(&mesh, 0, 10)], true), 128);
        give(&mut cap, &mesh, levels()).unwrap();
        for hundredths in all {
            let drawn = triangles(&mut cap, &[scaled(&mesh, 0, hundredths)], true);
            assert_eq!(
                drawn,
                expected(hundredths, share),
                "{hundredths} {quality:?}"
            );
        }
    }
    // The two kinds of quality differ for some of them.
    assert!(all.iter().any(|&s| expected(s, 1.0) != expected(s, 0.6)));
}

/// Each level looks like a mesh that has only its triangles.
#[test]
fn a_level_is_drawn_with_its_own_triangles() {
    let mesh = sheet(12, 0);
    let mut cap = Capturer::new().unwrap();
    give(&mut cap, &mesh, levels()).unwrap();
    let mut pictures = Vec::new();
    for (hundredths, step) in [(300, 1), (100, 2), (50, 4), (25, 8)] {
        let data = MeshData3d {
            indices: squares(step),
            ..mesh.mesh().data().clone()
        };
        let data = GeneratedMesh3d::new(data).unwrap();
        let alone = RiggedMesh3d::new(data, mesh.skin().to_vec()).unwrap();
        let (level, stats) = draw(&mut cap, &scene(&[scaled(&mesh, 2, hundredths)], true));
        let (own, same) = draw(&mut cap, &scene(&[scaled(&alone, 2, hundredths)], true));
        assert_eq!(stats.triangles, same.triangles, "{hundredths}");
        assert!(level == own, "{hundredths}");
        pictures.push(level);
    }
    pictures.dedup();
    assert_eq!(pictures.len(), 4);
}

/// Actors in one pose share its bones, and each still has a level of its own.
#[test]
fn actors_in_one_pose_have_their_own_levels() {
    let mesh = sheet(12, 0);
    let mut cap = Capturer::new().unwrap();
    give(&mut cap, &mesh, levels()).unwrap();
    let mut actors = rows(&[Body::Made(mesh)], 3, 30);
    for (i, actor) in actors.iter_mut().enumerate() {
        actor.scale = Vec3Fx::splat(Fx::ratio([300, 90, 40, 25][i % 4], 100));
    }
    let (shared, stats) = draw(&mut cap, &scene(&actors, true));
    let (apart, more) = draw(&mut cap, &scene(&actors, false));
    assert!(shared == apart);
    assert_eq!(stats.triangles, more.triangles);
    assert_eq!((stats.poses, more.poses), (3, 30));
    assert_eq!(stats.triangles - 12, 8 * 128 + 8 * 32 + 7 * 8 + 7 * 2);
}

/// Bones that make an actor larger give it the level of a larger one, in each of the poses that are shared.
#[test]
fn large_bones_count_in_each_pose() {
    let mesh = sheet(12, 0);
    let mut cap = Capturer::new().unwrap();
    give(&mut cap, &mesh, levels()).unwrap();
    let mut list = stage();
    let sizes = [25, 300, 50, 100].map(|size| {
        let size = Vec3Fx::splat(Fx::ratio(size, 100));
        let bone = Affine3::from_trs(Vec3Fx::ZERO, QuatFx::IDENTITY, size);
        list.alloc_skin_pose(&[bone; 6])
    });
    let crowd = scene(&[scaled(&mesh, 0, 100)], true);
    for id in 0..8 {
        let mut item = crowd.items()[2].2.clone();
        if let DrawItem3d::RiggedMesh { skin_pose, .. } = &mut item {
            *skin_pose = sizes[id as usize % 4];
        }
        list.push(10 + id, item);
    }
    let (_, stats) = draw(&mut cap, &list);
    assert_eq!((stats.poses, stats.parts), (4, 9));
    assert_eq!(stats.triangles - 12, 2 * (2 + 128 + 8 + 32));
}

#[test]
fn a_bad_list_leaves_the_levels_that_are_there() {
    let mesh = sheet(12, 0);
    let small = [scaled(&mesh, 0, 50)];
    let mut cap = Capturer::new().unwrap();
    give(&mut cap, &mesh, levels()).unwrap();
    assert_eq!(triangles(&mut cap, &small, true), 8);
    let good = |start, step| (Fx::from_int(start), squares(step));
    let bad = [
        (vec![good(0, 2)], "farther"),
        (vec![good(-5, 2)], "farther"),
        (vec![good(50, 2), good(50, 4)], "farther"),
        (vec![good(50, 2), good(40, 4)], "farther"),
        (vec![good(50, 1)], "fewer"),
        (vec![good(50, 4), good(60, 4)], "fewer"),
        (vec![good(50, 4), good(60, 2)], "fewer"),
        (vec![good(50, 2), (Fx::from_int(60), vec![])], "fewer"),
        (vec![(Fx::ONE, vec![0, 1])], "list of triangles"),
        (vec![(Fx::ONE, vec![0, 1, 81])], "list of triangles"),
        (
            vec![good(50, 2), (Fx::from_int(60), vec![0, 1, u32::MAX])],
            "list of triangles",
        ),
    ];
    for (i, (list, about)) in bad.into_iter().enumerate() {
        let before = cap.composer().d3().generated_stats();
        let message = give(&mut cap, &mesh, list).unwrap_err();
        assert!(message.contains(about), "{i}: {message}");
        assert_eq!(triangles(&mut cap, &small, true), 8, "{i}");
        assert_eq!(cap.composer().d3().generated_stats(), before, "{i}");
        // Nor is the bad one there for the next time that the mesh is uploaded.
        for _ in 0..3 {
            triangles(&mut cap, &[], true);
        }
        assert_eq!(triangles(&mut cap, &small, true), 8, "{i}");
    }

    give(&mut cap, &mesh, vec![good(50, 8)]).unwrap();
    assert_eq!(triangles(&mut cap, &small, true), 2);
    give(&mut cap, &mesh, vec![]).unwrap();
    assert_eq!(triangles(&mut cap, &small, true), 128);
}

/// Another mesh has none of them, and they come back with the mesh after it was dropped.
#[test]
fn levels_stay_with_their_mesh() {
    let (mesh, other) = (sheet(12, 0), sheet(9, 3));
    let mut cap = Capturer::new().unwrap();
    give(&mut cap, &mesh, levels()).unwrap();
    assert_eq!(triangles(&mut cap, &[scaled(&other, 0, 10)], true), 128);
    assert_eq!(triangles(&mut cap, &[scaled(&mesh, 0, 10)], true), 2);
    for _ in 0..4 {
        assert_eq!(triangles(&mut cap, &[], true), 0);
    }
    assert_eq!(cap.composer().d3().generated_stats().meshes, 0);
    assert_eq!(triangles(&mut cap, &[scaled(&mesh, 0, 10)], true), 2);
}

/// The surfaces of a diagnostic picture have the level of the picture, and its lines are those of the whole mesh.
#[test]
fn diagnostic_pictures_show_levels() {
    let mesh = sheet(12, 0);
    let list = scene(&[scaled(&mesh, 2, 90)], true);
    let (mut with, mut without) = (Capturer::new().unwrap(), Capturer::new().unwrap());
    give(&mut with, &mesh, vec![(Fx::from_int(50), squares(8))]).unwrap();
    let mut same = |pass| {
        let pixels = |cap: &mut Capturer| {
            let image = cap.capture_pass_3d(&list, &DrawList::default(), SIZE, pass);
            image.unwrap().pixels
        };
        pixels(&mut with) == pixels(&mut without)
    };
    assert!(!same(CapturePass3d::ObjectId));
    assert!(same(CapturePass3d::Wireframe));
}
