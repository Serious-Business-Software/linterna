//! The coarse mesh of a model that is loaded piece by piece is there at all times and is looked at as large as the full one.

mod support {
    pub mod packed_ball;
}

use assets3d::{ChunkCodec, L3d2ChunkSpec, L3dView, ModelAsset3d, write_l3d2_container};
use devtools::models3d_cook::{ModelPackOptions, cook_model_to_l3d2, cook_streamed_model};
use game::d3::{Mesh3dId, ModelPack, Shading3d};
use render::capture::Capturer;
use render::d3::Renderer3d;
use render::gpu::Gpu;
use render::pipeline::OFFSCREEN_FORMAT;
use std::sync::LazyLock;
use support::packed_ball::{BALLS, alone, camera, draw};

fn leak(blob: Vec<u8>) -> Mesh3dId {
    let blobs = vec![&*blob.leak()].leak();
    let pack = Box::leak(Box::new(ModelPack { blobs }));
    Mesh3dId { pack, index: 0 }
}

/// The ball in pieces, and whole.
static BOTH: LazyLock<[Vec<u8>; 2]> = LazyLock::new(|| {
    let full = BALLS[1];
    let model = ModelAsset3d::decode_l3d(full.pack.blobs[usize::from(full.index)]).unwrap();
    let options = ModelPackOptions::default();
    let streamed = cook_streamed_model(&model, &options).unwrap().0;
    [streamed, cook_model_to_l3d2(&model, &options).unwrap()]
});

#[test]
fn a_part_is_as_large_as_all_its_clusters() {
    let gpu = Gpu::new_headless().unwrap();
    let mut renderer = Renderer3d::new(&gpu, OFFSCREEN_FORMAT);
    let [streamed, whole] = BOTH.each_ref().map(|blob| {
        let model = renderer.ensure_model(&gpu, leak(blob.clone())).unwrap();
        let part = &model.submeshes[0];
        (part.around, part.streamed.as_ref().map(|s| s.pages.len()))
    });
    assert!(streamed.1 > Some(4) && whole.1.is_none());
    for k in 0..3 {
        assert!((streamed.0.middle[k] - whole.0.middle[k]).abs() < 1e-5);
        assert!((streamed.0.half[k] - whole.0.half[k]).abs() < 1e-5);
    }
    assert!(renderer.take_model_messages().is_empty());
}

#[test]
fn a_damaged_list_of_pages_leaves_the_coarse_mesh() {
    let view = L3dView::parse(&BOTH[0]).unwrap();
    let tags = [
        *b"SIM0", *b"META", *b"VERT", *b"INDX", *b"TEXD", *b"PDIR", *b"PAGE",
    ];
    let mut chunks = tags.map(|tag| (tag, view.chunk_bytes(tag).unwrap().into_owned()));
    // A version that does not exist.
    chunks[5].1[0] = 99;
    let specs = chunks.each_ref().map(|(tag, raw)| L3d2ChunkSpec {
        tag: *tag,
        codec: ChunkCodec::Raw,
        align_log2: 4,
        flags: 0,
        raw,
    });
    let mesh = leak(write_l3d2_container(view.header(), &specs).unwrap());
    let gpu = Gpu::new_headless().unwrap();
    let mut renderer = Renderer3d::new(&gpu, OFFSCREEN_FORMAT);
    let part = &renderer.ensure_model(&gpu, mesh).unwrap().submeshes[0];
    assert!(part.streamed.is_none() && part.clusters.is_none());
    let messages = renderer.take_model_messages();
    assert!(
        messages.len() == 1 && messages[0].contains("damaged pages"),
        "{messages:?}"
    );
    let list = alone(mesh, camera([0, 0, 200], [0, 0, 0], 60), Shading3d::Pbr);
    let (picture, stats) = draw(&mut Capturer::new().unwrap(), &list);
    assert!(stats.triangles > 0 && picture.chunks_exact(4).any(|p| p != &picture[..4]));
}
