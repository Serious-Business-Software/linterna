//! Which lamps cast and which maps are drawn shows in no picture, but for shadows that fade.

mod support {
    pub mod every_kind;
    pub mod lamp_pictures;
    pub mod lamps;
}

use fixed::{Angle, Fx, Vec3Fx, WorldPos3};
use game::DrawList;
use game::d3::{Camera3d, DrawItem3d, DrawList3d, Light3dKind, Projection3d};
use game::render::Viewport;
use render::capture::Capturer;
use support::every_kind::Things;
use support::lamp_pictures::{Eye, apart, strong};
use support::lamps::{SIZE, at, block, camera, draw, light, point, scene, shadowed, spot};

#[test]
fn a_picture_with_every_map_drawn_is_the_same() {
    let mut cap = Capturer::new().unwrap();
    let things = Things::new();
    let mut skipped = 0;
    for k in 0..24 {
        // Close to a wall and around it, so that what is in view is at the edges of maps, and their middles elsewhere.
        let (a, b) = (k * 37 % 41 - 20, k * 23 % 37 - 18);
        let items = [
            point([a, 25 + k % 7, b], 90),
            spot([b, 50, a], [a, 0, b], 120, 40 + k * 2),
            block([0, -1, 0], [200, 2, 200]),
            block([a / 2, 15, b / 2 + 12], [20, 10, 4]),
            block([-22, 15, 0], [2, 30, 40]),
        ];
        let eye = [a + 15 + k, 10 + k % 5 * 12, 30 - 3 * k];
        let mut list = scene(camera(eye, [b, 5, a / 2]), &items);
        if k % 4 == 3 {
            things.push(&mut list, 12);
        }
        let list = shadowed(&list, 8);
        cap.composer().d3_mut().draw_unseen(false);
        let some = draw(&mut cap, &list);
        cap.composer().d3_mut().draw_unseen(true);
        let all = draw(&mut cap, &list);
        assert_eq!(all.lamps.skipped, 0);
        skipped += some.lamps.skipped;
        assert!(some.pixels == all.pixels, "view {k}");
    }
    assert!(skipped > 20, "{skipped}");
}

/// A lamp between a low wall and the floor behind it.
fn posts(strengths: &[i32]) -> Vec<DrawItem3d> {
    let mut items = vec![block([0, -1, 0], [900, 2, 200])];
    for (k, &strength) in (0..).zip(strengths) {
        let x = k * 24 - 96;
        items.push(strong(&point([x, 20, 0], 40), strength));
        items.push(block([x, 10, 6], [8, 2, 6]));
    }
    items
}

#[test]
fn lamps_lose_their_shadows_bit_by_bit_along_a_path() {
    let mut cap = Capturer::new().unwrap();
    let items = posts(&[9, 14, 10, 12, 8, 13, 9, 12, 10]);
    // The floor in the shadow beside each lamp.
    let places: Vec<[i32; 3]> = (0..9).map(|k| [k * 24 - 96, 0, 13]).collect();
    let fine = |v: i32| Fx::ratio(v, 100);
    let mut shot = |x: i32, most: u8| {
        let mut camera = camera([0, 180, 140], [0, 0, 0]);
        let moved = Vec3Fx::new(fine(x), Fx::ZERO, Fx::ZERO);
        camera.eye = camera.eye.offset(moved);
        let list = shadowed(&scene(camera, &items), most);
        let pixels = draw(&mut cap, &list).pixels;
        places
            .clone()
            .into_iter()
            .map(move |[a, b, c]| {
                // In hundredths, so that the same place of the floor is read.
                let eye = Eye([x, 1800, 1400], [x, 0, 0]);
                eye.green(&pixels, [a * 10, b * 10, c * 10])
            })
            .collect::<Vec<i32>>()
    };
    let path: Vec<i32> = (-60..=60).map(|k| k * 10).collect();
    let most = 4;
    let along: Vec<Vec<i32>> = path.iter().map(|&x| shot(x, most)).collect();
    let (mut least, mut largest, mut step) = ([255; 9], [0; 9], 0);
    for (n, greens) in along.iter().enumerate() {
        for k in 0..9 {
            least[k] = greens[k].min(least[k]);
            largest[k] = greens[k].max(largest[k]);
            if n > 0 {
                step = (greens[k] - along[n - 1][k]).abs().max(step);
            }
        }
    }
    let changed = (0..9).filter(|&k| largest[k] > least[k] + 40).count();
    assert!(changed >= 2, "{least:?} {largest:?}");
    assert!(step <= 12, "a shadow changed by {step} at once");
}

#[test]
fn nine_equal_lamps_cast_nothing_and_eight_all_do() {
    let mut cap = Capturer::new().unwrap();
    let eye = Eye([0, 90, 90], [0, 0, 0]);
    let mut shot = |lamps: usize, most: u8| {
        let mut items = vec![
            block([0, -1, 0], [200, 2, 200]),
            block([0, 15, 0], [20, 2, 20]),
        ];
        items.extend(vec![strong(&point([0, 30, 0], 90), 3); lamps]);
        let list = shadowed(&scene(camera(eye.0, eye.1), &items), most);
        let drawn = draw(&mut cap, &list);
        (eye.green(&drawn.pixels, [0, 0, 5]), drawn)
    };
    let (lit, nine, eight) = (shot(9, 0), shot(9, 8), shot(8, 8));
    assert!(nine.1.pixels == lit.1.pixels);
    assert_eq!([nine.1.lamps.lamps, eight.1.lamps.lamps], [0, 8]);
    assert!(eight.0 < lit.0 - 60, "{} {}", eight.0, lit.0);
}

fn split(which: usize, part: Viewport) -> Camera3d {
    let (eye, to) = [([60, 50, 60], [0, 0, 0]), ([-70, 30, 10], [0, 5, 0])][which];
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(50),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    let camera = Camera3d::look_at(at(eye), at(to), Vec3Fx::Y, projection);
    Camera3d {
        viewport: part,
        ..camera
    }
}

#[test]
fn two_cameras_each_draw_what_they_draw_alone() {
    let mut cap = Capturer::new().unwrap();
    let items = posts(&[9, 14, 10, 12, 8, 13, 9, 12, 10]);
    let list = |cameras: &[Camera3d]| {
        let mut list = scene(cameras[0], &items);
        cameras[1..].iter().for_each(|&c| list.add_camera(c));
        shadowed(&list, 3)
    };
    let half = |x: i32| Viewport {
        x: Fx::ratio(x, 2),
        y: Fx::ZERO,
        w: Fx::ratio(1, 2),
        h: Fx::ONE,
    };
    let [wide, high] = SIZE;
    let both = list(&[split(0, half(0)), split(1, half(1))]);
    let both = cap.capture_3d(&both, &DrawList::default(), [2 * wide, high]);
    let both = both.unwrap();
    let stats = cap.composer().d3().lamp_shadow_stats();
    assert_eq!(stats.lamps, 6);
    for which in 0..2 {
        let alone = list(&[split(which, Viewport::FULL)]);
        let alone = draw(&mut cap, &alone).pixels;
        let left = which * wide as usize;
        let rows = (0..high as usize).flat_map(|y| {
            let from = (y * 2 * wide as usize + left) * 4;
            both.pixels[from..from + 4 * wide as usize].to_vec()
        });
        // One camera smooths edges up to the other, so the seam is left out.
        let seam = if which == 0 { wide as usize - 2 } else { 0 };
        let inside =
            |(k, _): &(usize, (u8, &u8))| !(seam..seam + 2).contains(&(k / 4 % wide as usize));
        let pairs = rows.zip(&alone).enumerate().filter(inside);
        let worst = pairs.map(|(_, (a, b))| a.abs_diff(*b)).max().unwrap();
        assert!(worst <= 2, "camera {which}: {worst}");
    }
}

#[test]
fn a_lamp_that_comes_on_makes_no_texture() {
    let mut cap = Capturer::new().unwrap();
    let eye = camera([0, 90, 90], [0, 0, 0]);
    let sizes = [0, 1, 5].map(|lamps| {
        let list = shadowed(&scene(eye, &posts(&vec![9; lamps])), 8);
        draw(&mut cap, &list).lamps.texture_bytes
    });
    assert_eq!(sizes, [3072 * 4096 * 4; 3]);
    let fewer = draw(&mut cap, &shadowed(&scene(eye, &posts(&[9; 2])), 3));
    assert_eq!(fewer.lamps.texture_bytes, 3072 * 2048 * 4);
    let none = draw(&mut cap, &scene(eye, &posts(&[9; 2])));
    assert_eq!(none.lamps.texture_bytes, 0);
}

#[test]
fn a_spot_without_a_direction_casts_nothing() {
    let mut cap = Capturer::new().unwrap();
    let kind = Light3dKind::Spot {
        pos: WorldPos3::ORIGIN,
        direction: Vec3Fx::ZERO,
        range: Fx::from_int(9),
        inner_cone: Angle::from_degrees(20),
        outer_cone: Angle::from_degrees(30),
    };
    let mut list: DrawList3d = scene(camera([0, 90, 90], [0, 0, 0]), &[light(kind, true)]);
    list.push(3, block([0, 20, 0], [10, 10, 10]));
    let [off, on] = [0, 8].map(|most| draw(&mut cap, &shadowed(&list, most)));
    assert_eq!(on.lamps.lamps, 0);
    assert!(apart(&off.pixels, &on.pixels) == 0);
}
