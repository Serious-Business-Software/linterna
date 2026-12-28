//! Large parts get more simpler versions, which are drawn from further away.

mod support {
    pub mod ball;
    pub mod parts;
}

use assets3d::{L3d2SubmeshMeta, L3dView};
use devtools::models3d_cook::{ModelPackOptions, cook_model_to_l3d2};
use game::d3::AlphaMode3d;
use support::ball::ball;
use support::parts::{model, part};

fn packed(n: i32, lod_ratios: Option<Vec<f32>>) -> L3d2SubmeshMeta {
    let options = ModelPackOptions {
        lod_ratios,
        ..ModelPackOptions::default()
    };
    let model = model(vec![part(&ball(n, 0.1))], AlphaMode3d::Opaque);
    let bytes = cook_model_to_l3d2(&model, &options).unwrap();
    let view = L3dView::parse(&bytes).unwrap();
    view.meta().unwrap().submeshes.remove(0)
}

#[test]
fn the_number_of_whole_versions_grows_with_the_part() {
    for (n, versions) in [(6, 1), (12, 3), (20, 4), (28, 5)] {
        let packed = packed(n, None);
        assert_eq!(packed.lods.len(), versions, "{n}");
    }
}

#[test]
fn each_version_is_simpler_and_starts_further_away() {
    let lods = packed(28, None).lods;
    assert!(lods.is_sorted_by(|a, b| a.min_distance_fx < b.min_distance_fx));
    assert!(lods.is_sorted_by(|a, b| a.index_count > b.index_count));
    assert!(lods[4].index_count * 15 < lods[0].index_count);
}

#[test]
fn versions_that_were_asked_for_are_not_added_to() {
    assert_eq!(packed(28, Some(vec![1.0, 0.3])).lods.len(), 2);
    assert_eq!(packed(28, Some(vec![1.0])).lods.len(), 1);
}
