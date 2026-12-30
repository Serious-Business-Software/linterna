//! Blobs on the screen: a ball looks like a ball, only a skin whose shapes changed is sent to the graphics card, and the
//! passes that name and measure what is in a picture know them.

mod support {
    pub mod dug;
}

use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{AlphaMode3d, Blob3, DrawItem3d, DrawList3d, Material3d, Pose3d, Primitive3d};
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::d3::{BlobStats3d, CapturePass3d};
use render::readback::RgbaImage;
use support::dug::{different, scene, v};

const SIZE: [u32; 2] = [240, 180];

fn picture(cap: &mut Capturer, list: &DrawList3d) -> RgbaImage {
    cap.capture_3d(list, &DrawList::default(), SIZE).unwrap()
}

fn stats(cap: &mut Capturer) -> BlobStats3d {
    cap.composer().d3().blob_stats()
}

fn pose(x: i32) -> Pose3d {
    Pose3d {
        pos: WorldPos3::ORIGIN.offset(v(x, 0, 0)),
        rot: QuatFx::IDENTITY,
    }
}

fn balls(places: &[Vec3Fx]) -> Blob3 {
    let mut blob = Blob3::new(Fx::ONE);
    for (i, at) in places.iter().enumerate() {
        blob.ball(*at, Fx::from_int(2), i as u8).unwrap();
    }
    blob
}

fn item(x: i32, blob: Blob3) -> DrawItem3d {
    DrawItem3d::Blob {
        pose: pose(x),
        blob,
        colors: Vec::new(),
        material: Material3d::pbr(Color::Green),
        cells: 40,
        cast_shadows: true,
    }
}

fn with(items: &[DrawItem3d]) -> DrawList3d {
    let mut list = scene(v(2, 6, 9), true);
    for item in items {
        list.push(1, item.clone());
    }
    list
}

#[test]
fn a_blob_with_one_ball_looks_like_a_ball() {
    let mut cap = Capturer::new().unwrap();
    let ball = DrawItem3d::Primitive {
        pose: pose(0),
        scale: Vec3Fx::splat(Fx::from_int(4)),
        shape: Primitive3d::Sphere,
        material: Material3d::pbr(Color::Green),
        cast_shadows: true,
    };
    let (blob, ball) = (with(&[item(0, balls(&[Vec3Fx::ZERO]))]), with(&[ball]));
    let (blob, ball) = (picture(&mut cap, &blob), picture(&mut cap, &ball));
    assert!(different(&ball, &picture(&mut cap, &with(&[]))) > 3000);
    // Both are made of flat triangles, though not the same ones, so the edge and the shine differ a little.
    let pixels = blob.pixels.chunks_exact(4).zip(ball.pixels.chunks_exact(4));
    let far = |(a, b): &(&[u8], &[u8])| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 12);
    let wrong = pixels.filter(far).count();
    assert!(wrong < 120, "{wrong} pixels");
}

#[test]
fn only_a_blob_whose_shapes_changed_is_sent() {
    let mut cap = Capturer::new().unwrap();
    let mut draw = |items: &[DrawItem3d]| {
        picture(&mut cap, &with(items));
        stats(&mut cap)
    };
    let (still, two) = (balls(&[Vec3Fx::ZERO]), balls(&[v(0, 0, 0), v(2, 0, 0)]));
    let first = draw(&[item(0, still.clone())]);
    assert_eq!((first.blobs, first.uploads), (1, 1));
    assert!(first.bytes > 10_000 && first.triangles > 1000);
    assert_eq!(draw(&[item(0, still.clone())]), first, "nothing changed");
    assert_eq!(draw(&[item(1, still.clone())]), first, "it only moved");
    assert_eq!(draw(&[item(1, two.clone())]).uploads, 2);
    // Two with one number are both kept.
    let both = [item(0, two), item(3, still)];
    let second = draw(&both);
    assert_eq!((second.blobs, second.uploads), (2, 3));
    assert_eq!(draw(&both), second);
    for _ in 0..3 {
        draw(&[]);
    }
    let held = draw(&[]);
    assert_eq!((held.blobs, held.bytes), (0, 0));
}

#[test]
fn a_blob_without_parts_draws_nothing() {
    let mut cap = Capturer::new().unwrap();
    let nothing = picture(&mut cap, &with(&[]));
    let empty = picture(&mut cap, &with(&[item(0, Blob3::new(Fx::ONE))]));
    assert_eq!(different(&nothing, &empty), 0);
}

#[test]
fn parts_have_their_colors_and_a_blob_can_be_glass() {
    let mut cap = Capturer::new().unwrap();
    let mut look = |alpha: u8, alpha_mode| {
        let DrawItem3d::Blob { pose, blob, .. } = item(0, balls(&[v(-2, 0, 0), v(2, 0, 0)])) else {
            unreachable!()
        };
        let blob = DrawItem3d::Blob {
            pose,
            blob,
            colors: vec![Color::Red, Color::Blue],
            material: Material3d {
                alpha_mode,
                ..Material3d::pbr(Color::Rgba(Rgba::new(255, 255, 255, alpha)))
            },
            cells: 40,
            cast_shadows: false,
        };
        picture(&mut cap, &with(&[blob]))
    };
    let count = |image: &RgbaImage, f: &dyn Fn([i32; 3]) -> bool| {
        image
            .pixels
            .chunks_exact(4)
            .filter(|p| f([0, 1, 2].map(|k| i32::from(p[k]))))
            .count()
    };
    let solid = look(255, AlphaMode3d::Opaque);
    let red = count(&solid, &|p| p[0] > 2 * p[2] + 20 && p[0] > 60);
    let blue = count(&solid, &|p| p[2] > 2 * p[0] + 20 && p[2] > 60);
    assert!(red > 1000 && blue > 1000, "{red} and {blue}");
    // The sky is magenta, and shows through glass everywhere.
    let glass = look(60, AlphaMode3d::Blend);
    let through = count(&glass, &|p| p[0] > 120 && p[2] > 120);
    let sky = count(&solid, &|p| p[0] > 120 && p[2] > 120);
    assert!(through > sky + 4000, "{through} and {sky}");
}

#[test]
fn diagnostic_passes_show_blobs() {
    let mut cap = Capturer::new().unwrap();
    let (none, some) = (with(&[]), with(&[item(0, balls(&[Vec3Fx::ZERO]))]));
    let solid = different(&picture(&mut cap, &none), &picture(&mut cap, &some));
    for pass in [
        CapturePass3d::Depth,
        CapturePass3d::WorldNormal,
        CapturePass3d::ObjectId,
        CapturePass3d::Wireframe,
    ] {
        let mut shot = |list: &DrawList3d| {
            let flat = DrawList::default();
            cap.capture_pass_3d(list, &flat, SIZE, pass).unwrap()
        };
        let (before, after) = (shot(&none), shot(&some));
        let count = different(&before, &after);
        assert!(4 * count > solid, "{pass:?}: {count} of {solid}");
    }
}
