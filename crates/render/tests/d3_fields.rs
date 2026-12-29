//! Ground that is dug while it is drawn looks like a mesh of the same triangles, throws shadows, has no gaps between its
//! blocks, and only what an edit changed is sent to the graphics card again.

mod support {
    pub mod dug;
}

use fixed::{Fx, Vec3Fx};
use game::d3::{DrawItem3d, DrawList3d, Field3, FieldLook3d};
use game::{Color, DrawList};
use render::capture::Capturer;
use render::d3::FieldStats3d;
use render::readback::RgbaImage;
use support::dug::{as_mesh, carve, different, ground, item, look, scene, v};

const SIZE: [u32; 2] = [240, 180];

fn picture(cap: &mut Capturer, list: &DrawList3d) -> RgbaImage {
    cap.capture_3d(list, &DrawList::default(), SIZE).unwrap()
}

fn stats(cap: &mut Capturer) -> FieldStats3d {
    cap.composer().d3().field_stats()
}

fn seen_from(cap: &mut Capturer, eye: Vec3Fx, shadows: bool, item: DrawItem3d) -> RgbaImage {
    let mut list = scene(eye, shadows);
    list.push(1, item);
    picture(cap, &list)
}

#[test]
fn dug_ground_looks_like_a_mesh_of_its_triangles() {
    let (mut cap, mut field) = (Capturer::new().unwrap(), ground());
    let eye = v(4, 11, 9);
    let mut last = None;
    for hole in [None, Some(v(2, 0, 2)), Some(v(-4, 0, -1))] {
        if let Some(at) = hole {
            carve(&mut field, at, 22);
        }
        let drawn = seen_from(&mut cap, eye, false, item(&field, look()));
        let mesh = seen_from(&mut cap, eye, false, as_mesh(&field));
        let wrong = different(&drawn, &mesh);
        assert!(wrong < 20, "{wrong} pixels");
        if let Some(last) = last.replace(drawn.clone()) {
            assert!(different(&drawn, &last) > 300, "the hole shows");
        }
    }
}

#[test]
fn ground_shades_itself() {
    let (mut cap, mut field) = (Capturer::new().unwrap(), ground());
    carve(&mut field, v(0, 0, 0), 25);
    let mut look = |shadows| seen_from(&mut cap, v(0, 14, 1), shadows, item(&field, look()));
    let (without, with) = (look(false), look(true));
    let bright = |image: &RgbaImage, i: usize| -> u32 {
        image.pixels[4 * i..4 * i + 3]
            .iter()
            .map(|c| u32::from(*c))
            .sum()
    };
    let count = |f: &dyn Fn(u32, u32) -> bool| {
        let pixels = 0..(SIZE[0] * SIZE[1]) as usize;
        pixels
            .filter(|i| f(bright(&without, *i), bright(&with, *i)))
            .count()
    };
    let darker = count(&|without, with| with + 60 < without);
    assert!(
        darker > 200,
        "the low sun leaves part of the hole dark: {darker}"
    );
    assert_eq!(count(&|without, with| with > without + 6), 0);
}

#[test]
fn no_sky_shows_between_blocks() {
    let (mut cap, mut field) = (Capturer::new().unwrap(), ground());
    for i in 0..12 {
        carve(&mut field, v(i * 5 % 13 - 6, 0, i * 7 % 13 - 6), 12);
    }
    // Close enough that the ground fills the picture, from places that are no round numbers.
    for i in 0..12 {
        let part = |n: i32| Fx::ratio(n * i % 97 - 48, 61);
        let eye = Vec3Fx::new(part(37), Fx::from_int(6) + part(53), part(71));
        let image = seen_from(&mut cap, eye, false, item(&field, look()));
        let sky = image
            .pixels
            .chunks_exact(4)
            .filter(|p| p[1] < 10 && p[0] > 245);
        assert_eq!(sky.count(), 0, "from {eye:?}");
    }
}

#[test]
fn only_changed_blocks_are_sent() {
    let (mut cap, mut field) = (Capturer::new().unwrap(), ground());
    let eye = v(4, 11, 9);
    let mut draw = |field: &Field3, look: FieldLook3d| {
        seen_from(&mut cap, eye, false, item(field, look));
        stats(&mut cap)
    };
    let first = draw(&field, look());
    assert_eq!((first.fields, first.blocks as u64), (1, first.uploads));
    assert!(first.blocks >= 16);
    assert_eq!(draw(&field, look()), first, "nothing changed");
    let before = field.clone();
    carve(&mut field, v(2, 0, 2), 10);
    let changed = field.changed_blocks(&before).unwrap();
    let full = |b: &&[u32; 3]| !field.surface(**b).triangles.is_empty();
    let sent = changed.iter().filter(full).count() as u64;
    assert!((1..=8).contains(&sent), "{sent}");
    let second = draw(&field, look());
    assert_eq!(second.uploads, first.uploads + sent);
    // The same hole dug again in the old ground, as after a rollback.
    let mut again = before.clone();
    carve(&mut again, v(2, 0, 2), 10);
    assert_eq!(draw(&again, look()), second);
    let gray = FieldLook3d::colors(&[Color::Gray]);
    let third = draw(&again, gray);
    assert_eq!(third.uploads, second.uploads + second.blocks as u64);
}

#[test]
fn two_fields_with_one_number_are_both_kept() {
    let mut cap = Capturer::new().unwrap();
    let (one, mut two) = (ground(), ground());
    carve(&mut two, v(0, 0, 0), 20);
    let mut list = scene(v(4, 11, 9), false);
    list.push(1, item(&one, look()));
    list.push(1, item(&two, look()));
    picture(&mut cap, &list);
    let first = stats(&mut cap);
    assert_eq!(first.fields, 2);
    picture(&mut cap, &list);
    assert_eq!(stats(&mut cap), first);
}

#[test]
fn memory_is_released_soon_after_the_last_draw() {
    let (mut cap, field) = (Capturer::new().unwrap(), ground());
    let eye = v(4, 11, 9);
    seen_from(&mut cap, eye, false, item(&field, look()));
    assert!(stats(&mut cap).bytes > 10_000);
    for next in [scene(eye, false), DrawList3d::default(), scene(eye, false)] {
        picture(&mut cap, &next);
    }
    let held = stats(&mut cap);
    assert_eq!((held.fields, held.blocks, held.bytes), (0, 0, 0));
}
