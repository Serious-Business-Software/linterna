//! The pictures that show the clusters of large meshes and how much detail everything is drawn with.

mod support {
    pub mod every_kind;
    pub mod packed_ball;
}

use assets3d::ModelAsset3d;
use devtools::models3d_cook::{ModelPackOptions, cook_model_to_l3d2};
use fixed::{Affine3, Fx, QuatFx};
use game::DrawList;
use game::d3::{DrawItem3d, DrawList3d, Lighting3d, Mesh3dId, ModelPack, Pose3d, Shading3d};
use render::capture::{CapturePass3d, Capturer};
use render::d3::{ONE_PIECE_RGB, cluster_rgb, detail_level_rgb};
use render::gpu::Gpu;
use std::collections::BTreeMap;
use support::every_kind::{KINDS, Things, glass};
use support::packed_ball::{BALLS, FULL, SIZE, alone, at, camera, draw, item, plain, views};

const CLUSTERS: CapturePass3d = CapturePass3d::Clusters;
const LEVELS: CapturePass3d = CapturePass3d::DetailLevels;

fn pixels(cap: &mut Capturer, list: &DrawList3d, pass: CapturePass3d) -> Vec<[u8; 4]> {
    let picture = cap.capture_pass_3d(list, &DrawList::default(), SIZE, pass);
    let pixels = picture.unwrap().pixels;
    let four = pixels.chunks_exact(4);
    four.map(|p| [p[0], p[1], p[2], p[3]]).collect()
}

/// How many pixels have each color, without those that show nothing. They show something exactly where the picture of
/// ids does.
fn colors(cap: &mut Capturer, list: &DrawList3d, pass: CapturePass3d) -> BTreeMap<[u8; 3], u32> {
    let seen = pixels(cap, list, pass);
    let ids = pixels(cap, list, CapturePass3d::ObjectId);
    let mut count = BTreeMap::new();
    for (i, (p, id)) in seen.iter().zip(&ids).enumerate() {
        assert_eq!(p[3], id[3], "pixel {i}");
        if p[3] != 0 {
            *count.entry([p[0], p[1], p[2]]).or_default() += 1;
        }
    }
    count
}

fn level_of(color: [u8; 3]) -> u32 {
    let known = (0..10).find(|&l| detail_level_rgb(l) == color);
    known.unwrap_or_else(|| panic!("{color:?} is no level"))
}

fn levels(cap: &mut Capturer, list: &DrawList3d) -> Vec<u32> {
    let colors = colors(cap, list, LEVELS);
    let mut levels: Vec<_> = colors.into_keys().map(level_of).collect();
    levels.sort_unstable();
    levels
}

#[test]
fn colors_are_easy_to_tell_apart() {
    let apart = |a: [u8; 3], b: [u8; 3]| (0..3).map(|k| a[k].abs_diff(b[k])).max().unwrap();
    for a in 0..10 {
        assert!(apart(detail_level_rgb(a), ONE_PIECE_RGB) > 60, "level {a}");
        for b in 0..a {
            let far = apart(detail_level_rgb(a), detail_level_rgb(b));
            assert!(far > 60, "levels {a} and {b}: {far}");
        }
    }
    assert_eq!(detail_level_rgb(9), detail_level_rgb(u32::MAX));
    for part in 0..5 {
        for c in 0..200 {
            let own = cluster_rgb(part, c);
            let gray = own.iter().max().unwrap() - own.iter().min().unwrap();
            assert!(gray > 90, "{own:?} is close to gray");
            for near in 1..5 {
                let far = apart(own, cluster_rgb(part, c + near));
                assert!(far > 40, "{c} and {}: {far}", c + near);
            }
            for near in 1..64 {
                assert_ne!(own, cluster_rgb(part, c + near));
            }
        }
    }
}

fn show_a_ball(cap: &mut Capturer) {
    let table: Vec<_> = (0..64).map(|c| cluster_rgb(0, c)).collect();
    let (mut most, mut simplest) = (0, 0);
    for (i, camera) in views().into_iter().enumerate() {
        let list = alone(BALLS[0], camera, Shading3d::Pbr);
        let clusters = colors(cap, &list, CLUSTERS);
        assert!(clusters.keys().all(|c| table.contains(c)), "view {i}");
        most = most.max(clusters.len());
        simplest = simplest.max(*levels(cap, &list).last().unwrap());
    }
    assert!(most > 25, "{most} colors");
    assert!(simplest >= 4, "{simplest}");
    // The bumps of a ball close by, and a ball so far away that a few pixels show it.
    let [near, far] = [130, 6000].map(|away| {
        let from = camera([0, 0, away], [0, 0, 0], 60);
        levels(cap, &alone(BALLS[0], from, Shading3d::Pbr))
    });
    assert!(near[0] <= 1 && far[0] >= 4, "{near:?} {far:?}");
}

#[test]
fn a_ball_in_clusters_shows_them_and_their_levels() {
    show_a_ball(&mut Capturer::new().unwrap());
}

/// OpenGL ES 3.0 is the nearest thing to WebGL2 outside a browser. Skipped where there is none.
#[test]
fn a_ball_in_clusters_shows_them_with_opengl_es() {
    match Gpu::new_gles() {
        Ok(gpu) => show_a_ball(&mut Capturer::with_gpu(gpu)),
        Err(e) => eprintln!("a_ball_in_clusters_shows_them_with_opengl_es: skipped: {e:#}"),
    }
}

/// The average level over the picture, and whether it has more than one.
fn average(cap: &mut Capturer, away: i32) -> (f32, bool) {
    let from = camera([0, 0, away], [0, 0, 0], 60);
    let colors = colors(cap, &alone(BALLS[0], from, Shading3d::Pbr), LEVELS);
    let sum: u32 = colors.iter().map(|(c, n)| level_of(*c) * n).sum();
    let average = sum as f32 / colors.values().sum::<u32>() as f32;
    (average, colors.len() > 1)
}

#[test]
fn detail_falls_with_distance_and_differs_within_a_mesh() {
    let mut cap = Capturer::new().unwrap();
    let seen = [130, 200, 250, 300, 700, 1000, 1500, 2500, 4000, 6000];
    let seen = seen.map(|away| average(&mut cap, away));
    assert!(seen.windows(2).all(|w| w[0].0 <= w[1].0), "{seen:?}");
    assert!(seen[9].0 > seen[0].0 + 3.0, "{seen:?}");
    assert!(seen.iter().filter(|s| s.1).count() > 2, "{seen:?}");
}

/// The ball in full and in two simpler versions, on one bone or on none.
fn versions(on_a_bone: bool) -> Mesh3dId {
    let full = BALLS[1];
    let mut model = ModelAsset3d::decode_l3d(full.pack.blobs[usize::from(full.index)]).unwrap();
    if on_a_bone {
        model.submeshes[0].bone_palette = vec![0];
        for v in &mut model.submeshes[0].vertices {
            v.weights_unorm16x4 = [65535, 0];
        }
    }
    let options = ModelPackOptions {
        lod_ratios: Some(vec![1.0, 0.5, 0.25]),
        ..ModelPackOptions::default()
    };
    let blob: &'static [u8] = Vec::leak(cook_model_to_l3d2(&model, &options).unwrap());
    let pack = Box::leak(Box::new(ModelPack {
        blobs: Vec::leak(vec![blob]),
    }));
    Mesh3dId { pack, index: 0 }
}

fn skinned(list: &mut DrawList3d, mesh: Mesh3dId) {
    let skin_pose = list.push_skin_pose(&[Affine3::IDENTITY]);
    let morph_weights = list.push_morph_weights(&[]);
    let DrawItem3d::Mesh { pose, scale, .. } =
        item(mesh, at(0, 0, 0), Fx::ONE, plain(Shading3d::Pbr))
    else {
        unreachable!()
    };
    let drawn = DrawItem3d::SkinnedMesh {
        pose: Pose3d {
            rot: QuatFx::IDENTITY,
            ..pose
        },
        scale,
        mesh,
        group_mask: u64::MAX,
        skin_pose,
        morph_weights,
        material_override: None,
        cast_shadows: false,
    };
    list.push(2, drawn);
}

/// How far away the camera is, and how much it sees.
const ZOOMS: [(i32, i32); 7] = [
    (150, 8),
    (300, 8),
    (150, 40),
    (200, 40),
    (400, 40),
    (900, 40),
    (4000, 40),
];

#[test]
fn whole_versions_show_which_one_is_drawn() {
    let mut cap = Capturer::new().unwrap();
    for on_a_bone in [false, true] {
        let mesh = versions(on_a_bone);
        let mut seen = Vec::new();
        for (away, degrees) in ZOOMS {
            let mut list = DrawList3d::new();
            list.set_camera(camera([0, 0, away], [0, 0, 0], degrees));
            if on_a_bone {
                skinned(&mut list, mesh);
            } else {
                let ball = item(mesh, at(0, 0, 0), Fx::ONE, plain(Shading3d::Pbr));
                list.push(2, ball);
            }
            let triangles = draw(&mut cap, &list).1.triangles;
            let halved = (FULL as f32 / triangles as f32).log2().round() as u32;
            assert_eq!(
                levels(&mut cap, &list),
                [halved],
                "at {away}, {degrees} degrees"
            );
            let flat = colors(&mut cap, &list, CLUSTERS);
            assert!(
                flat.into_keys().eq([ONE_PIECE_RGB]),
                "at {away}, {degrees} degrees"
            );
            seen.push(halved);
        }
        seen.dedup();
        assert_eq!(seen, [0, 1, 2], "on a bone: {on_a_bone}");
    }
}

#[test]
fn a_part_without_bones_of_a_skinned_model_shows_its_clusters() {
    let mut cap = Capturer::new().unwrap();
    let mut list = DrawList3d::new();
    list.set_camera(camera([0, 0, 160], [0, 0, 0], 60));
    skinned(&mut list, BALLS[0]);
    assert!(colors(&mut cap, &list, CLUSTERS).len() > 20);
    assert!(levels(&mut cap, &list)[0] <= 1);
}

/// The picture draws those in full, since the order of their triangles can be seen.
#[test]
fn a_see_through_mesh_is_in_one_piece() {
    let mut cap = Capturer::new().unwrap();
    let mut list = DrawList3d::new();
    list.set_camera(camera([0, 0, 3000], [0, 0, 0], 10));
    list.push(2, item(BALLS[0], at(0, 0, 0), Fx::ONE, glass()));
    // The picture of ids keeps its clusters, whose outline is simpler.
    let mut shown = |pass| {
        let mut seen = pixels(&mut cap, &list, pass);
        seen.retain(|p| p[3] != 0);
        seen.sort_unstable();
        seen.dedup();
        seen
    };
    let [gray, full] = [ONE_PIECE_RGB, detail_level_rgb(0)].map(|[r, g, b]| [[r, g, b, 255]]);
    assert_eq!(shown(CLUSTERS), gray);
    assert_eq!(shown(LEVELS), full);
    let triangles = draw(&mut cap, &list).1.triangles;
    assert_eq!(triangles, FULL, "the picture draws it in full");
}

#[test]
fn what_has_one_version_is_gray() {
    let mut cap = Capturer::new().unwrap();
    let things = Things::new();
    let mut shown = Vec::new();
    for (i, kind) in KINDS.iter().enumerate() {
        let mut list = DrawList3d::new();
        list.set_camera(camera([0, 0, 1200], [0, 0, 0], 60));
        things.push(&mut list, i);
        for pass in [CLUSTERS, LEVELS] {
            let colors = colors(&mut cap, &list, pass);
            assert!(
                colors.keys().all(|c| *c == ONE_PIECE_RGB),
                "{kind}: {colors:?}"
            );
            if pass == LEVELS && !colors.is_empty() {
                shown.push(*kind);
            }
        }
    }
    for kind in [
        "primitive",
        "generated mesh",
        "height field",
        "particle",
        "splats",
    ] {
        assert!(shown.contains(&kind), "{kind} is not in {shown:?}");
    }
}

#[test]
fn the_ordinary_picture_stays_the_same() {
    let list = {
        let near = camera([40, 30, 160], [0, 0, 0], 60);
        let mut list = alone(BALLS[0], near, Shading3d::Pbr);
        list.set_lighting(Lighting3d::default());
        list
    };
    let never = draw(&mut Capturer::new().unwrap(), &list);
    let mut cap = Capturer::new().unwrap();
    for pass in [CLUSTERS, LEVELS] {
        colors(&mut cap, &list, pass);
        let after = draw(&mut cap, &list);
        assert!(after.0 == never.0, "after {pass:?}");
        assert_eq!(after.1.triangles, never.1.triangles);
    }
}
