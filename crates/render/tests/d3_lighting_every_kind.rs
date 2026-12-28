//! With light between surfaces on, every kind of thing is still drawn, in the same order of depth, and the kinds that do
//! not take it look as they did.

mod support {
    pub mod every_kind;
}

use game::DrawList;
use game::d3::{DrawList3d, Lighting3d};
use render::capture::{CapturePass3d, Capturer};
use render::gpu::Gpu;
use render::readback::RgbaImage;
use support::every_kind::{KINDS, Things, glass, place, pose, solid};

const SIZE: [u32; 2] = [240, 160];

fn draw(cap: &mut Capturer, list: &DrawList3d) -> RgbaImage {
    cap.capture_3d(list, &DrawList::default(), SIZE).unwrap()
}

/// The most that any channel of a pixel differs by.
fn differ(a: &RgbaImage, b: &RgbaImage) -> Vec<u8> {
    let (a, b) = (a.pixels.chunks_exact(4), b.pixels.chunks_exact(4));
    a.zip(b)
        .map(|(a, b)| (0..4).map(|c| a[c].abs_diff(b[c])).max().unwrap())
        .collect()
}

/// Takes each thing out in turn. What that changes in the ordinary picture is where the thing is seen, past the bar and
/// before the wall. It must be seen in just those places with the light setting too.
fn all_kinds_are_seen(cap: &mut Capturer) {
    let things = Things::new();
    let on = Some(Lighting3d::default());
    let [off_all, on_all] = [None, on].map(|l| draw(cap, &things.scene(None, l)));
    for (i, name) in KINDS.iter().enumerate() {
        let off = differ(&off_all, &draw(cap, &things.scene(Some(i), None)));
        let on = differ(&on_all, &draw(cap, &things.scene(Some(i), on)));
        let seen: Vec<usize> = (0..off.len()).filter(|&p| off[p] > 40).collect();
        assert!(
            seen.len() > if i < 14 { 100 } else { 8 },
            "{name}: {}",
            seen.len()
        );
        let missing = seen.iter().filter(|&&p| on[p] <= 20).count();
        assert_eq!(missing, 0, "{name}: gone from {missing} of {}", seen.len());
        let through = (0..off.len()).filter(|&p| on[p] > 60 && off[p] < 4).count();
        assert_eq!(
            through, 0,
            "{name}: seen through something in {through} places"
        );
    }
}

#[test]
fn every_kind_is_drawn_where_it_was() {
    all_kinds_are_seen(&mut Capturer::new().unwrap());
}

/// OpenGL ES 3.0 is the nearest thing to WebGL2 outside a browser. Skipped where there is none.
#[test]
fn every_kind_is_drawn_with_opengl_es() {
    match Gpu::new_gles() {
        Ok(gpu) => all_kinds_are_seen(&mut Capturer::with_gpu(gpu)),
        Err(e) => eprintln!("every_kind_is_drawn_with_opengl_es: skipped: {e:#}"),
    }
}

#[test]
fn the_kinds_that_take_no_such_light_look_as_before() {
    let mut cap = Capturer::new().unwrap();
    let things = Things::new();
    let [off, on] = [None, Some(Lighting3d::default())].map(|lighting| {
        let mut list = things.scene(None, lighting);
        let glass = solid(pose(0, -60), [20, 4, 2], glass());
        list.push(40, glass);
        draw(&mut cap, &list)
    });
    let change = differ(&off, &on);
    // The camera is 12 units away and sees 11.2 units in 160 pixels.
    let pixel = |[x, y]: [i32; 2]| {
        let to = |half: i32, v: i32| (half * 100 + v * 143) / 100;
        (to(80, -y) * 240 + to(120, x)) as usize
    };
    for i in [2, 1, 5, 10, 11, 12, 13] {
        let [x, y] = place(i);
        let most = change[pixel([x, y + 3])];
        assert!(most <= 3, "{}: {most}", KINDS[i]);
    }
    for sky in [[-78, 50], [78, 50], [-78, -50], [0, 52]] {
        assert_eq!(change[pixel(sky)], 0, "the sky at {sky:?}");
    }
    assert!(change.iter().any(|&c| c > 8), "nothing takes the light");
}

#[test]
fn the_diagnostic_pictures_do_not_change() {
    let mut cap = Capturer::new().unwrap();
    let things = Things::new();
    for pass in [
        CapturePass3d::Depth,
        CapturePass3d::WorldNormal,
        CapturePass3d::ObjectId,
        CapturePass3d::Wireframe,
    ] {
        let [off, on] = [None, Some(Lighting3d::default())].map(|lighting| {
            let list = things.scene(None, lighting);
            cap.capture_pass_3d(&list, &DrawList::default(), SIZE, pass)
                .unwrap()
        });
        assert_eq!(off.pixels, on.pixels, "{pass:?}");
    }
}

#[test]
fn a_picture_without_the_setting_is_the_same_after_one_with_it() {
    let things = Things::new();
    let mut cap = Capturer::new().unwrap();
    let list = things.scene(None, None);
    let before = draw(&mut cap, &list);
    draw(&mut cap, &things.scene(None, Some(Lighting3d::default())));
    assert_eq!(draw(&mut cap, &list).pixels, before.pixels);
}
