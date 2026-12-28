//! Which parts are packed in clusters, which get simpler versions as a whole, and what is said when detail is left out.

mod support {
    pub mod ball;
    pub mod parts;
}

use assets3d::{L3d2Meta, L3dView, ModelAsset3d, SubmeshAsset3d};
use devtools::models3d_cook::{ModelPackOptions, cook_model_with_notes};
use devtools::models3d_levels::{CLUSTER_MIN_TRIS, PartLevels, fit_levels};
use devtools::models3d_opt::optimize_submesh;
use game::d3::AlphaMode3d;
use support::ball::ball;
use support::parts::{model, moving, part};

struct Packed {
    bytes: Vec<u8>,
    meta: L3d2Meta,
    /// The parts with clusters.
    clustered: Vec<u32>,
    notes: Vec<String>,
}

fn pack(model: &ModelAsset3d, lod_ratios: Option<Vec<f32>>) -> Packed {
    let options = ModelPackOptions {
        lod_ratios,
        ..ModelPackOptions::default()
    };
    let (bytes, notes) = cook_model_with_notes(model, &options).unwrap();
    let view = L3dView::parse(&bytes).unwrap();
    let meta = view.meta().unwrap();
    let clustered = view.clusters(&meta).unwrap().iter().map(|c| c.0).collect();
    Packed {
        bytes,
        meta,
        clustered,
        notes,
    }
}

/// The corners of each triangle of the part, in a set order.
fn corners(part: &SubmeshAsset3d) -> Vec<[[u32; 3]; 3]> {
    let at = |i: &u32| part.vertices[*i as usize].pos;
    let mut all: Vec<_> = part
        .indices
        .chunks_exact(3)
        .map(|t| {
            let mut t = [at(&t[0]), at(&t[1]), at(&t[2])];
            let first = (0..3).min_by_key(|&i| t[i]).unwrap();
            t.rotate_left(first);
            t
        })
        .collect();
    all.sort_unstable();
    all
}

#[test]
fn a_large_rigid_part_is_packed_in_clusters() {
    let [small, large] = [ball(20, 0.1), ball(42, 0.1)].map(|m| part(&m));
    assert!(large.indices.len() / 3 >= CLUSTER_MIN_TRIS);
    let model = model(vec![small, large], AlphaMode3d::Opaque);
    let packed = pack(&model, None);
    assert_eq!(packed.clustered, [1]);
    assert_eq!(packed.meta.submeshes[1].lods.len(), 1);
    assert_eq!(packed.notes, Vec::<String>::new());
    let read = ModelAsset3d::decode_l3d(&packed.bytes).unwrap();
    for (was, is) in model.submeshes.iter().zip(&read.submeshes) {
        assert!(corners(was) == corners(is));
    }
    // What the simulation reads does not depend on the levels of detail.
    let plain = pack(&model, Some(vec![1.0]));
    assert!(plain.clustered.is_empty());
    let [a, b] = [&packed, &plain].map(|p| *L3dView::parse(&p.bytes).unwrap().header());
    assert_eq!(a.sim_sha256, b.sim_sha256);
    assert_eq!(a.sim_fingerprint, b.sim_fingerprint);
    assert_ne!(a.render_fingerprint, b.render_fingerprint);
}

#[test]
fn packing_gives_the_same_bytes_with_any_number_of_threads() {
    let model = model(vec![part(&ball(42, 0.1))], AlphaMode3d::Opaque);
    let run = |threads| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build();
        pool.unwrap().install(|| pack(&model, None).bytes)
    };
    assert!(run(1) == run(7));
}

#[test]
fn parts_that_move_or_are_see_through_keep_whole_versions() {
    let rock = || part(&ball(42, 0.1));
    for (what, model) in [
        ("see-through", model(vec![rock()], AlphaMode3d::Blend)),
        ("moving", model(vec![moving(rock())], AlphaMode3d::Opaque)),
    ] {
        let packed = pack(&model, None);
        assert!(packed.clustered.is_empty(), "{what}");
        let lods = &packed.meta.submeshes[0].lods;
        assert_eq!(lods.len(), 5, "{what}");
        assert!(lods.is_sorted_by(|a, b| a.min_distance_fx < b.min_distance_fx));
        assert!(lods[4].index_count * 15 < lods[0].index_count, "{what}");
    }
    let asked = pack(
        &model(vec![rock()], AlphaMode3d::Opaque),
        Some(vec![1.0, 0.3]),
    );
    assert!(asked.clustered.is_empty());
    assert_eq!(asked.meta.submeshes[0].lods.len(), 2);
}

/// So large that its simplest versions would only be drawn further away than a pack can say.
#[test]
fn versions_that_would_be_too_far_away_are_named() {
    let (mut places, tris) = ball(42, 0.1);
    for v in places.iter_mut().flatten() {
        *v *= 4_000.0;
    }
    let packed = pack(
        &model(vec![part(&(places, tris))], AlphaMode3d::Blend),
        None,
    );
    let versions = packed.meta.submeshes[0].lods.len();
    assert!((3..5).contains(&versions), "{versions}");
    let missing = format!("{} fewer simpler versions", 5 - versions);
    assert!(
        matches!(&packed.notes[..], [n] if n.contains(&missing)),
        "{:?}",
        packed.notes
    );
}

#[test]
fn a_part_that_cannot_be_made_simpler_is_named() {
    // Each triangle has its own corners, as when every edge is hard.
    let (positions, tris) = ball(42, 0.1);
    let mut loose = part(&(positions, tris));
    loose.vertices = loose
        .indices
        .iter()
        .map(|&i| loose.vertices[i as usize])
        .collect();
    for (i, v) in loose.vertices.iter_mut().enumerate() {
        v.uv0 = [(i as f32).to_bits(), 0];
    }
    loose.indices = (0..loose.vertices.len() as u32).collect();
    let packed = pack(&model(vec![loose], AlphaMode3d::Opaque), None);
    let [note] = &packed.notes[..] else {
        panic!("{:?}", packed.notes);
    };
    assert!(
        note.contains("\"rock\"") && note.contains("21168"),
        "{note}"
    );
}

#[test]
fn what_does_not_fit_is_left_out_and_named() {
    let optimized =
        [ball(42, 0.1), ball(28, 0.1), ball(6, 0.1)].map(|m| optimize_submesh(&part(&m), false));
    let fresh = || -> Vec<_> {
        let levels = |o| (o, PartLevels::new(o, None, false));
        optimized.iter().map(levels).collect()
    };
    let mut parts = fresh();
    assert!(fit_levels(&mut parts, usize::MAX).is_empty());
    // The clusters of all parts share a chunk with four bytes of its own.
    let sizes = parts.iter().filter_map(|p| p.1.clusters.as_ref());
    let bytes: usize = sizes.map(|c| c.byte_len()).sum();
    fit_levels(&mut parts, bytes + 4);
    assert!(parts[0].1.clusters.is_some());
    fit_levels(&mut parts, bytes + 3);
    assert!(parts[0].1.clusters.is_none());
    parts = fresh();
    // Room for the full meshes and a little more, but not for the clusters.
    let full: usize = optimized.iter().map(|o| o.indices_u32.len() * 2).sum();
    let limit = full + 1_000;
    let notes = fit_levels(&mut parts, limit);
    assert!(parts[0].1.clusters.is_none());
    let bytes: usize = parts.iter().map(|p| p.1.indices.len() * 2).sum();
    assert!(bytes <= limit, "{bytes} of {limit}");
    for (i, (opt, levels)) in parts.iter().enumerate() {
        assert_eq!(levels.lods[0].index_count as usize, opt.indices_u32.len());
        let end = levels.lods.last().unwrap();
        assert_eq!(
            (end.index_offset + end.index_count) as usize,
            levels.indices.len()
        );
        let lost = PartLevels::new(opt, None, true).lods.len() - levels.lods.len();
        let named = notes.iter().filter(|n| n.0 == i).count();
        assert_eq!(named, lost + usize::from(i == 0), "part {i}");
    }
    // Nothing is left to leave out: the full meshes stay, and writing the pack says that they are too large.
    fit_levels(&mut parts, 0);
    assert!(parts.iter().all(|p| p.1.lods.len() == 1));
}
