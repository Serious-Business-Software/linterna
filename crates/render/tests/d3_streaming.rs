//! A model that is loaded piece by piece has no hole at any time, and looks like one that is loaded whole in the end.

mod support {
    pub mod packed_ball;
}

use assets3d::{L3dView, ModelAsset3d};
use devtools::models3d_cook::{ModelPackOptions, cook_model_to_l3d2, cook_streamed_model};
use game::DrawList;
use game::d3::{DrawList3d, Mesh3dId, ModelPack, Shading3d};
use render::capture::{CapturePass3d, Capturer};
use render::d3::StreamingStats3d;
use render::gpu::Gpu;
use std::sync::LazyLock;
use support::packed_ball::{BALLS, SIZE, alone, camera, draw, views};

fn leak(blobs: Vec<Vec<u8>>) -> Vec<Mesh3dId> {
    let blobs: Vec<&'static [u8]> = blobs.into_iter().map(|b| &*b.leak()).collect();
    let count = blobs.len() as u16;
    let pack: &'static ModelPack = Box::leak(Box::new(ModelPack {
        blobs: blobs.leak(),
    }));
    (0..count).map(|index| Mesh3dId { pack, index }).collect()
}

fn blob(mesh: Mesh3dId) -> &'static [u8] {
    mesh.pack.blobs[usize::from(mesh.index)]
}

/// The ball loaded piece by piece and loaded whole.
static BOTH: LazyLock<[Mesh3dId; 2]> = LazyLock::new(|| {
    let model = ModelAsset3d::decode_l3d(blob(BALLS[1])).unwrap();
    let options = ModelPackOptions::default();
    let streamed = cook_streamed_model(&model, &options).unwrap().0;
    let whole = cook_model_to_l3d2(&model, &options).unwrap();
    leak(vec![streamed, whole]).try_into().unwrap()
});

/// Loads a few pieces a frame, as a game that runs does.
fn live() -> Capturer {
    let mut cap = Capturer::new().unwrap();
    cap.composer().d3_mut().stream_at_once(false);
    cap
}

fn stats(cap: &mut Capturer) -> StreamingStats3d {
    cap.composer().d3().streaming()
}

/// Draws until everything that the list needs is loaded, and says how many pictures that took.
fn settle(cap: &mut Capturer, list: &DrawList3d) -> usize {
    for turn in 1..100 {
        draw(cap, list);
        let StreamingStats3d { chosen, ready, .. } = stats(cap);
        if chosen == ready {
            return turn;
        }
    }
    panic!("never settled: {:?}", stats(cap));
}

fn pass(cap: &mut Capturer, list: &DrawList3d, pass: CapturePass3d) -> Vec<u8> {
    let picture = cap.capture_pass_3d(list, &DrawList::default(), SIZE, pass);
    picture.unwrap().pixels
}

fn different(a: &[u8], b: &[u8]) -> usize {
    let pixels = a.chunks_exact(4).zip(b.chunks_exact(4));
    pixels.filter(|(a, b)| a != b).count()
}

fn ends_like_the_whole(cap: &mut Capturer) {
    let mut most = 0;
    for (i, camera) in views().into_iter().enumerate() {
        let [streamed, whole] = BOTH.map(|mesh| alone(mesh, camera, Shading3d::Pbr));
        settle(cap, &streamed);
        most = most.max(stats(cap).chosen);
        let [a, b] = [&streamed, &whole].map(|list| draw(cap, list).0);
        // Triangles come in another order, which shows where two are equally near.
        assert!(different(&a, &b) <= 8, "view {i}: {}", different(&a, &b));
        // Which clusters out of view are drawn along with their neighbors depends on their order.
        cap.composer().d3_mut().draw_unseen(true);
        let [a, b] = [&streamed, &whole].map(|list| draw(cap, list).1);
        assert_eq!(a.triangles, b.triangles, "view {i}");
        assert_eq!(a.shadow_triangles, b.shadow_triangles, "view {i}");
        cap.composer().d3_mut().draw_unseen(false);
    }
    assert!(most > 3, "{most} pages");
}

#[test]
fn it_ends_like_the_model_that_is_loaded_whole() {
    ends_like_the_whole(&mut live());
}

/// OpenGL ES 3.0 is the nearest thing to WebGL2 outside a browser. Skipped where there is none.
#[test]
fn it_ends_like_the_whole_model_with_opengl_es() {
    match Gpu::new_gles() {
        Ok(gpu) => {
            let mut cap = Capturer::with_gpu(gpu);
            cap.composer().d3_mut().stream_at_once(false);
            ends_like_the_whole(&mut cap)
        }
        Err(e) => eprintln!("it_ends_like_the_whole_model_with_opengl_es: skipped: {e:#}"),
    }
}

/// Every row of a picture of a ball shows it in one piece.
fn no_hole(ids: &[u8]) -> bool {
    ids.chunks_exact(SIZE[0] as usize * 4).all(|row| {
        let shown: Vec<bool> = row.chunks_exact(4).map(|p| p[3] != 0).collect();
        shown.windows(2).filter(|w| w[0] != w[1]).count() <= 2
    })
}

#[test]
fn while_it_loads_there_is_no_hole() {
    let from = camera([0, 0, 130], [0, 0, 0], 60);
    let [streamed, whole] = BOTH.map(|mesh| alone(mesh, from, Shading3d::Pbr));
    let mut cap = live();
    let best = pass(&mut cap, &whole, CapturePass3d::ObjectId);
    assert!(no_hole(&best));
    let mut triangles = Vec::new();
    loop {
        triangles.push(draw(&mut cap, &streamed).1.triangles);
        let ids = pass(&mut cap, &streamed, CapturePass3d::ObjectId);
        assert!(no_hole(&ids));
        assert!(different(&ids, &best) < 300, "{}", different(&ids, &best));
        let StreamingStats3d { chosen, ready, .. } = stats(&mut cap);
        if chosen == ready {
            break;
        }
    }
    assert!(triangles.is_sorted(), "{triangles:?}");
    assert!(triangles.len() > 1, "all was there at once");
    assert!(
        triangles[0] * 3 < triangles.last().unwrap() * 2,
        "{triangles:?}"
    );
}

#[test]
fn diagnostic_pictures_load_and_show_the_same_clusters() {
    let from = camera([0, 0, 130], [0, 0, 0], 60);
    let [streamed, whole] = BOTH.map(|mesh| alone(mesh, from, Shading3d::Pbr));
    let mut cap = live();
    let mut seen = Vec::new();
    for _ in 0..9 {
        seen = pass(&mut cap, &streamed, CapturePass3d::DetailLevels);
    }
    let StreamingStats3d { chosen, ready, .. } = stats(&mut cap);
    assert!(chosen == ready && chosen > 3);
    let best = pass(&mut cap, &whole, CapturePass3d::DetailLevels);
    assert!(different(&seen, &best) <= 8);
}

#[test]
fn a_damaged_page_leaves_a_coarser_place_and_is_told_once() {
    let mut bytes = blob(BOTH[0]).to_vec();
    let view = L3dView::parse(&bytes).unwrap();
    let paged = view.pages(&view.meta().unwrap()).unwrap();
    let page = paged.parts[0].1.pages[1];
    bytes[paged.start + page.first as usize + 9] ^= 0xFF;
    let mesh = leak(vec![bytes])[0];
    let list = alone(mesh, camera([0, 0, 130], [0, 0, 0], 60), Shading3d::Pbr);
    let mut cap = live();
    // A picture for people prints the message.
    for _ in 0..12 {
        pass(&mut cap, &list, CapturePass3d::ObjectId);
    }
    let StreamingStats3d { chosen, ready, .. } = stats(&mut cap);
    assert_eq!(ready + 1, chosen);
    assert!(no_hole(&pass(&mut cap, &list, CapturePass3d::ObjectId)));
    let messages = cap.composer().d3_mut().take_model_messages();
    assert!(
        messages.len() == 1 && messages[0].contains("damaged page"),
        "{messages:?}"
    );
}

#[test]
fn memory_is_given_back_when_nothing_is_streamed_any_more() {
    let list = alone(BOTH[0], camera([0, 0, 130], [0, 0, 0], 60), Shading3d::Pbr);
    let mut cap = live();
    settle(&mut cap, &list);
    assert!(stats(&mut cap).bytes > 0);
    let empty = DrawList3d::new();
    for _ in 0..310 {
        cap.capture_3d(&empty, &DrawList::default(), [8, 8])
            .unwrap();
    }
    let after = stats(&mut cap);
    assert_eq!((after.loaded, after.bytes), (0, 0));
    // It is loaded again when it is needed again.
    assert!(settle(&mut cap, &list) > 0);
    assert!(stats(&mut cap).loaded > 3);
}

#[test]
fn a_capture_is_the_same_whatever_was_drawn_before() {
    let scenes = [130, 2000, 170, 6000, 150].map(|away| {
        let from = camera([0, 0, away], [30, 0, 0], 60);
        alone(BOTH[0], from, Shading3d::Pbr)
    });
    let mut one = Capturer::new().unwrap();
    let mut running = live();
    for (i, list) in scenes.iter().enumerate() {
        let fresh = draw(&mut Capturer::new().unwrap(), list);
        assert!(draw(&mut one, list) == fresh, "scene {i}");
        let StreamingStats3d { chosen, ready, .. } = stats(&mut one);
        assert!(chosen == ready && (chosen > 0 || i % 2 == 1), "scene {i}");
        // A game that stands still gets there too.
        settle(&mut running, list);
        assert!(draw(&mut running, list) == fresh, "scene {i}");
        let levels = CapturePass3d::DetailLevels;
        let fresh = pass(&mut Capturer::new().unwrap(), list, levels);
        assert!(pass(&mut one, list, levels) == fresh, "scene {i}");
    }
}

fn within(memory: u32) -> DrawList3d {
    let mut list = alone(BOTH[0], camera([0, 0, 130], [0, 0, 0], 60), Shading3d::Pbr);
    list.set_streaming_memory(memory);
    list
}

#[test]
fn too_little_memory_makes_the_model_coarser_and_no_hole() {
    let mut cap = Capturer::new().unwrap();
    let mut triangles = Vec::new();
    for memory in [0, 1, 64] {
        let list = within(memory);
        triangles.push(draw(&mut cap, &list).1.triangles);
        let now = stats(&mut cap);
        assert!(no_hole(&pass(&mut cap, &list, CapturePass3d::ObjectId)));
        assert_eq!(now.chosen, now.ready);
        assert!(now.bytes <= u64::from(memory) << 20, "{now:?}");
        // A page and what it is drawn with take 184 KiB.
        assert_eq!(now.chosen, now.wanted.min(memory * 1024 / 184), "{now:?}");
        assert!(now.wanted > 5);
    }
    assert!(triangles[0] > 0);
    assert!(triangles.is_sorted_by(|a, b| a < b), "{triangles:?}");
}

#[test]
fn another_memory_is_the_same_as_having_had_it_all_along() {
    let mut cap = Capturer::new().unwrap();
    let mut running = live();
    for memory in [64, 1, 7, 0, 64, 1] {
        let list = within(memory);
        let fresh = draw(&mut Capturer::new().unwrap(), &list);
        assert!(draw(&mut cap, &list) == fresh, "{memory}");
        settle(&mut running, &list);
        assert!(draw(&mut running, &list) == fresh, "{memory}");
    }
}
