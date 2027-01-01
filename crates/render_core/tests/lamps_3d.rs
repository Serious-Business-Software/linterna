//! Which lamps of a view cast shadows, how strong, and the maps that each of them has.

use render_core::lamps3d::{
    Cone3d, Lamp3d, LampFace3d, atlas_size, cast_shares, face_matters, face_side, lamp_faces,
};
use render_core::view3d::{Box3, ClipView};

type Mat = [[f32; 4]; 4];

/// A camera at the origin that looks along -z, 90 degrees wide and high.
fn camera() -> Mat {
    let (near, far) = (0.1f32, 100.0f32);
    let a = far / (near - far);
    [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, a, -1.0],
        [0.0, 0.0, a * near, 0.0],
    ]
}

fn view() -> ClipView {
    ClipView::new(&camera())
}

fn point(place: [f32; 3], range: f32) -> Lamp3d {
    Lamp3d {
        place,
        range,
        strength: 1.0,
        cone: None,
        casts: true,
    }
}

fn spot(way: [f32; 3], degrees: f32) -> Lamp3d {
    Lamp3d {
        cone: Some(Cone3d {
            way,
            outer_cos: degrees.to_radians().cos(),
        }),
        ..point([0.0, 0.0, -5.0], 10.0)
    }
}

fn clip(m: &Mat, p: [f32; 3]) -> [f32; 4] {
    [0, 1, 2, 3].map(|r| m[0][r] * p[0] + m[1][r] * p[1] + m[2][r] * p[2] + m[3][r])
}

/// Where a point relative to the lamp is in the map, in texels from the upper left of the face, and its depth.
fn texel(face: &LampFace3d, p: [f32; 3]) -> [f32; 3] {
    let [x, y, z, w] = clip(&face.matrix, p);
    assert!(w > 0.0);
    let [_, _, wide, high] = face.rect.map(|v| v as f32);
    [
        (x / w * 0.5 + 0.5) * wide,
        (0.5 - y / w * 0.5) * high,
        z / w,
    ]
}

fn lamps_of(shares: &[(usize, f32)]) -> Vec<usize> {
    shares.iter().map(|s| s.0).collect()
}

#[test]
fn the_strongest_near_lamps_cast_in_the_order_of_the_list() {
    let mut lamps: Vec<Lamp3d> = (1..=6)
        .map(|k| point([0.0, 0.0, -4.0 * (7 - k) as f32], 3.0))
        .collect();
    assert_eq!(
        lamps_of(&cast_shares(&view(), &lamps, 3)),
        [3, 4, 5],
        "the three nearest"
    );
    lamps[0].strength = 1e4;
    assert_eq!(lamps_of(&cast_shares(&view(), &lamps, 3)), [0, 4, 5]);
    lamps[4].casts = false;
    lamps[5].strength = 0.0;
    assert_eq!(lamps_of(&cast_shares(&view(), &lamps, 3)), [0, 2, 3]);
    lamps[0].range = 0.0;
    assert_eq!(lamps_of(&cast_shares(&view(), &lamps, 2)), [2, 3]);
    assert!(cast_shares(&view(), &lamps, 0).is_empty());
}

#[test]
fn a_lamp_fades_before_it_loses_its_place() {
    let equal = vec![point([0.0, 0.0, -5.0], 4.0); 9];
    let all = cast_shares(&view(), &equal[..8], 8);
    assert!(all.len() == 8 && all.iter().all(|s| s.1 == 1.0));
    let nine = cast_shares(&view(), &equal, 8);
    assert_eq!(lamps_of(&nine), [0, 1, 2, 3, 4, 5, 6, 7]);
    assert!(nine.iter().all(|s| s.1 == 0.0), "{nine:?}");
    // The score grows with the root of the strength.
    let mut two = vec![point([0.0, 0.0, -5.0], 4.0); 2];
    for (times, share) in [(1.05f32, 0.5), (1.1, 1.0), (1.5, 1.0), (1.02, 0.2)] {
        two[1].strength = times * times;
        let found = cast_shares(&view(), &two, 1);
        assert_eq!(lamps_of(&found), [1]);
        assert!((found[0].1 - share).abs() < 1e-3, "{times}: {found:?}");
    }
}

#[test]
fn a_lamp_that_leaves_the_view_fades_to_nothing() {
    // The left side of the view at 10 ahead is 10 to the left. The ball is 2 wide, and a side stands at 45 degrees.
    let at = |past: f32| point([-10.0 - past * 2f32.sqrt(), 0.0, -10.0], 2.0);
    let rival = point([0.0, 0.0, -14.0], 1.0);
    let wins = |past: f32| lamps_of(&cast_shares(&view(), &[at(past), rival], 1)) == [0];
    assert!(wins(0.0) && wins(0.5) && !wins(1.9));
    assert!(cast_shares(&view(), &[at(1.99)], 1).len() == 1);
    assert!(cast_shares(&view(), &[at(2.01)], 1).is_empty());
    let behind = point([0.0, 0.0, 3.0], 2.0);
    assert!(cast_shares(&view(), &[behind], 1).is_empty());
}

#[test]
fn the_atlas_is_two_lamps_wide_and_fits_the_device() {
    assert_eq!(atlas_size(8, 512), [3072, 4096]);
    assert_eq!(atlas_size(4, 256), [1536, 1024]);
    assert_eq!(atlas_size(2, 256), [1536, 512]);
    assert_eq!(atlas_size(1, 256), [1536, 512]);
    assert_eq!(atlas_size(3, 256), [1536, 1024]);
    assert_eq!(face_side(8, 512, 8192), 512);
    assert_eq!(face_side(8, 512, 4095), 256);
    assert_eq!(face_side(2, 512, 2048), 256);
}

#[test]
fn a_point_lamp_has_six_faces_that_hold_every_way() {
    let (side, lamp) = (256u32, point([1.0, 2.0, -5.0], 10.0));
    let faces = lamp_faces(&lamp, 3, side);
    assert_eq!(faces.len(), 6);
    let corners: Vec<[u32; 2]> = faces.iter().map(|f| [f.rect[0], f.rect[1]]).collect();
    // The fourth lamp is on the right of the second row.
    let (x, y) = (3 * side, 2 * side);
    let wanted = [[0, 0], [1, 0], [2, 0], [0, 1], [1, 1], [2, 1]];
    assert_eq!(corners, wanted.map(|[c, r]| [x + c * side, y + r * side]));
    for (k, face) in faces.iter().enumerate() {
        assert_eq!(face.rect[2..], [side, side]);
        let (axis, sign) = (k / 2, if k % 2 == 0 { 1.0 } else { -1.0 });
        let along = |ahead: f32, a: f32, b: f32| {
            let mut p = [0.0; 3];
            p[axis] = sign * ahead;
            p[(axis + 1) % 3] = a * ahead;
            p[(axis + 2) % 3] = b * ahead;
            p
        };
        let [u, v, near] = texel(face, along(0.1, 0.0, 0.0));
        assert!((u - 128.0).abs() < 1e-3 && (v - 128.0).abs() < 1e-3);
        assert!(near.abs() < 1e-4, "the map begins at a hundredth: {near}");
        let far = texel(face, along(10.0, 0.0, 0.0))[2];
        assert!((far - 1.0).abs() < 1e-5, "{far}");
        // Two texels of the next face are in the map on each side.
        for (a, b) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
            let [u, v, _] = texel(face, along(3.0, a, b));
            for edge in [u, v] {
                assert!((edge.min(256.0 - edge) - 2.0).abs() < 1e-3, "{k}: {u} {v}");
            }
        }
        let wide = texel(face, along(1.0, 1.0, 0.0));
        let thin = texel(face, along(1.0, 1.0 - face.texel, 0.0));
        let moved = (wide[0] - thin[0]).hypot(wide[1] - thin[1]);
        assert!((moved - 1.0).abs() < 1e-2, "a texel at distance 1: {moved}");
    }
}

#[test]
fn no_map_is_a_mirror() {
    let hand = |m: &Mat| {
        let row = |r: usize| [m[0][r], m[1][r], m[2][r]];
        let ([a, b, c], [d, e, f], [g, h, i]) = (row(0), row(1), row(3));
        (a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g)).signum()
    };
    let wanted = hand(&camera());
    let ways = [[0.0, -1.0, 0.0], [0.6, 0.0, 0.8], [0.0, 1.0, 0.0]];
    let spots = ways.map(|way| spot(way, 30.0));
    for lamp in spots.iter().chain(&[point([0.0; 3], 4.0)]) {
        for face in lamp_faces(lamp, 0, 256) {
            assert_eq!(hand(&face.matrix), wanted);
        }
    }
}

#[test]
fn a_spot_has_one_square_around_its_cone() {
    for degrees in [0.2f32, 1.0, 20.0, 45.0, 60.0] {
        let faces = lamp_faces(&spot([0.0, -1.0, 0.0], degrees), 1, 256);
        assert_eq!(faces.len(), 1, "{degrees}");
        assert_eq!(faces[0].rect, [768, 0, 512, 512]);
        let held = degrees.max(1.0).to_radians();
        let band = (1.875 / held.cos().powi(2) + 1.0).ceil();
        for turn in 0..8 {
            let (s, c) = (turn as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
            let p = [c * held.tan() * 4.0, -4.0, s * held.tan() * 4.0];
            let [u, v, _] = texel(&faces[0], p);
            let off = (u - 256.0).hypot(v - 256.0);
            assert!(
                (256.0 - off - band).abs() < 0.02,
                "{degrees}: {off}, band {band}"
            );
        }
    }
    assert_eq!(lamp_faces(&spot([0.0, -1.0, 0.0], 61.0), 0, 256).len(), 6);
    let nowhere = spot([0.0; 3], 30.0);
    assert!(cast_shares(&view(), &[nowhere], 4).is_empty());
}

#[test]
fn a_face_that_no_picture_looks_at_does_not_matter() {
    let matters = |lamp: &Lamp3d, points_too: bool| -> Vec<bool> {
        let faces = lamp_faces(lamp, 0, 256);
        let one = |f: &LampFace3d| face_matters(&camera(), lamp, f, points_too);
        faces.iter().map(one).collect()
    };
    // In the middle of the view, every way can be seen.
    assert_eq!(
        matters(&point([0.0, 0.0, -20.0], 5.0), false),
        vec![true; 6]
    );
    // Behind the camera, only the map that looks ahead: light to the side runs along the side of the view and never in.
    let behind = point([0.0, 0.0, 3.0], 12.0);
    assert_eq!(
        matters(&behind, false),
        [false, false, false, false, false, true]
    );
    assert_eq!(matters(&behind, true), vec![true; 6]);
    // Past the left side, the way further left. What is looked up can be a little outside.
    let left = |past: f32| point([-10.0 - past, 0.0, -10.0], 4.0);
    assert!(!matters(&left(1.0), false)[1]);
    let texel = lamp_faces(&left(0.0), 0, 256)[1].texel;
    let largest_move = 1.875 * texel * 4.0 * 2f32.sqrt();
    assert!(matters(&left(largest_move * 0.9), false)[1]);
}

#[test]
fn a_wide_cone_needs_only_the_faces_it_reaches() {
    let down = |degrees: f32| {
        let lamp = Lamp3d {
            place: [0.0, 0.0, -20.0],
            ..spot([0.0, -1.0, 0.0], degrees)
        };
        let faces = lamp_faces(&lamp, 0, 256);
        let one = |f: &LampFace3d| face_matters(&camera(), &lamp, f, true);
        faces.iter().map(one).collect::<Vec<_>>()
    };
    // The corners of the upper face are 90 + 35.26 degrees from straight down.
    assert_eq!(down(70.0), [true, true, false, true, true, true]);
    assert_eq!(down(122.0), [true, true, false, true, true, true]);
    assert_eq!(down(126.0), vec![true; 6]);
    assert_eq!(down(180.0), vec![true; 6]);
    let aside = Lamp3d {
        place: [0.0, 0.0, -20.0],
        ..spot([1.0, 0.0, 0.0], 61.0)
    };
    let faces = lamp_faces(&aside, 0, 256);
    assert!(!face_matters(&camera(), &aside, &faces[1], true));
}

#[test]
fn a_box_meets_the_light_of_a_lamp() {
    let cube = Box3 {
        middle: [0.0; 3],
        half: [1.0; 3],
    };
    let at = |x: f32, y: f32| {
        let mut model = [[0.0f32; 4]; 4];
        (0..4).for_each(|k| model[k][k] = 1.0);
        model[3] = [x, y, 0.0, 1.0];
        cube.placed(&model)
    };
    assert!(at(2.9, 0.0).meets_ball([0.0; 3], 2.0));
    assert!(!at(3.1, 0.0).meets_ball([0.0; 3], 2.0));
    // Past a corner the way is longer.
    assert!(at(2.3, 2.3).meets_ball([0.0; 3], 2.0));
    assert!(!at(2.5, 2.5).meets_ball([0.0; 3], 2.0));
    assert!(at(0.0, 0.0).meets_ball([0.1, 0.0, 0.0], 0.01));
    let unknown = Box3::EVERYWHERE.placed(&camera());
    assert!(unknown.meets_ball([50.0; 3], 1.0));
}
