//! The passes that name, measure and outline what is in a 3D picture include ground that is dug, as one thing, and
//! OpenGL ES draws it like every other graphics library.

mod support {
    pub mod dug;
}

use fixed::Fx;
use game::DrawList;
use game::d3::{DrawItem3d, DrawList3d, Field3};
use render::capture::Capturer;
use render::d3::CapturePass3d;
use render::gpu::Gpu;
use render::readback::RgbaImage;
use support::dug::{as_mesh, carve, different, ground, item, look, scene, v};

const SIZE: [u32; 2] = [240, 180];

fn dug() -> Field3 {
    let mut field = ground();
    carve(&mut field, v(2, 0, 2), 22);
    carve(&mut field, v(-4, 0, -1), 18);
    field
}

fn with(item: DrawItem3d, shadows: bool) -> DrawList3d {
    let mut list = scene(v(4, 11, 9), shadows);
    list.push(77, item);
    list
}

fn capture(cap: &mut Capturer, list: &DrawList3d, pass: CapturePass3d) -> RgbaImage {
    cap.capture_pass_3d(list, &DrawList::default(), SIZE, pass)
        .unwrap()
}

/// How many pixels are neither those of an empty picture nor of the given color.
fn other_than(image: &RgbaImage, empty: &RgbaImage, color: [u8; 3]) -> usize {
    let pairs = image.pixels.chunks_exact(4);
    let pairs = pairs.zip(empty.pixels.chunks_exact(4));
    pairs.filter(|(a, b)| a != b && a[..3] != color).count()
}

fn check_passes(cap: &mut Capturer) {
    use CapturePass3d as P;
    let field = dug();
    let (ground, mesh) = (
        with(item(&field, look()), false),
        with(as_mesh(&field), false),
    );
    let bare = scene(v(4, 11, 9), false);
    for pass in [P::Depth, P::WorldNormal, P::ObjectId, P::Wireframe] {
        let [ground, mesh, bare] = [&ground, &mesh, &bare].map(|l| capture(cap, l, pass));
        assert!(different(&ground, &bare) > 5_000, "{pass:?}");
        let wrong = different(&ground, &mesh);
        assert!(wrong < 20, "{pass:?}: {wrong} pixels");
    }
    // Ground has one version and no clusters, so both of these are gray.
    for pass in [P::Clusters, P::DetailLevels] {
        let [ground, bare] = [&ground, &bare].map(|l| capture(cap, l, pass));
        assert!(different(&ground, &bare) > 5_000, "{pass:?}");
        assert_eq!(other_than(&ground, &bare, [128; 3]), 0, "{pass:?}");
    }
}

#[test]
fn every_pass_shows_the_ground() {
    let mut cap = Capturer::new().unwrap();
    check_passes(&mut cap);
    let list = with(item(&dug(), look()), false);
    let ids = cap.capture_ids_3d(&list, SIZE).unwrap().ids;
    let middle = (SIZE[0] * (SIZE[1] / 2) + SIZE[0] / 2) as usize;
    assert_eq!(ids[middle], Some(77));
    assert!(ids.iter().all(|id| [None, Some(77)].contains(id)));
}

/// OpenGL ES 3.0 is the nearest thing to WebGL2 outside a browser. Skipped where there is none.
#[test]
fn ground_draws_with_opengl_es() {
    let gpu = match Gpu::new_gles() {
        Ok(gpu) => gpu,
        Err(e) => {
            eprintln!("ground_draws_with_opengl_es: skipped: {e:#}");
            return;
        }
    };
    let mut cap = Capturer::with_gpu(gpu);
    check_passes(&mut cap);
    let list = with(item(&dug(), look()), true);
    let picture = |cap: &mut Capturer| cap.capture_3d(&list, &DrawList::default(), SIZE).unwrap();
    let (es, usual) = (picture(&mut cap), picture(&mut Capturer::new().unwrap()));
    let wrong = different(&es, &usual);
    let share = Fx::ratio(wrong as i32, (SIZE[0] * SIZE[1]) as i32);
    assert!(share < Fx::ratio(1, 50), "{wrong} pixels");
}
