//! A point lamp, or a spot too wide for one map, does not shine through walls on any side, and where its maps meet
//! nothing is seen.

mod support {
    pub mod lamp_pictures;
    pub mod lamps;
}

use fixed::{Angle, Fx, QuatFx, Vec3Fx};
use game::d3::{DrawItem3d, Pose3d, Primitive3d};
use render::capture::Capturer;
use support::lamp_pictures::{Eye, apart, strong};
use support::lamps::{block, camera, draw, grey, point, pose, scene, shadowed, spot};

/// The same things without lamps, with them, and with their shadows.
fn three(cap: &mut Capturer, eye: Eye, items: &[DrawItem3d], strength: i32) -> [Vec<u8>; 3] {
    let list = |strength| {
        let items: Vec<DrawItem3d> = items.iter().map(|i| strong(i, strength)).collect();
        scene(camera(eye.0, eye.1), &items)
    };
    let (dark, lit) = (list(0), list(strength));
    [dark, lit.clone(), shadowed(&lit, 8)].map(|list| draw(cap, &list).pixels)
}

/// Six walls around the middle, which their inner sides are `half` away from, and as thick as `thick`.
fn room(half: i32, thick: i32) -> Vec<DrawItem3d> {
    let wall = |k: i32| {
        let axis = (k / 2) as usize;
        let (mut place, mut size) = ([0; 3], [2 * (half + thick); 3]);
        place[axis] = (half + thick / 2) * (1 - k % 2 * 2);
        size[axis] = thick;
        block(place, size)
    };
    (0..6).map(wall).collect()
}

#[test]
fn a_wall_on_each_side_of_a_lamp_keeps_its_light_off() {
    let mut cap = Capturer::new().unwrap();
    let mut items = room(30, 4);
    items.push(point([0, 0, 0], 90));
    for side in 0..6 {
        let (axis, sign) = (side / 2, 1 - side as i32 % 2 * 2);
        let (mut place, mut size) = ([0; 3], [10; 3]);
        (place[axis], size[axis]) = (10 * sign, 4);
        items.push(block(place, size));
    }
    for side in 0..6 {
        let (axis, sign) = (side / 2, 1 - side as i32 % 2 * 2);
        let on = |across: i32| {
            let mut place = [across; 3];
            place[axis] = 30 * sign;
            place
        };
        let mut from = [20; 3];
        from[axis] = 0;
        let eye = Eye(from, on(0));
        let pictures = three(&mut cap, eye, &items, 30);
        let green = |at: [i32; 3]| pictures.each_ref().map(|p| eye.green(p, at));
        for across in [0, -10, -14] {
            let [dark, lit, shade] = green(on(across));
            assert!(lit > dark + 40, "side {side}: {dark} {lit}");
            assert!((shade - dark).abs() <= 1, "side {side}: {dark} {shade}");
        }
        let [_, lit, shade] = green(on(-23));
        assert!((shade - lit).abs() <= 1, "side {side}: {lit} {shade}");
    }
}

#[test]
fn no_line_is_seen_where_two_maps_meet() {
    let mut cap = Capturer::new().unwrap();
    for (lamp, range) in [([0, 0, 0], 80), ([11, -7, 4], 90), ([-20, 18, -15], 300)] {
        let mut items = room(30, 4);
        items.push(point(lamp, range));
        for to in [
            [30, 5, 9],
            [-30, 2, 8],
            [3, 30, 5],
            [4, -30, 6],
            [3, 7, 30],
            [30, 30, -30],
        ] {
            let eye = Eye(to.map(|v| -v * 2 / 3), to);
            let [_, lit, shadow] = three(&mut cap, eye, &items, 20);
            let worst = apart(&lit, &shadow);
            assert!(worst <= 2, "{lamp:?} to {to:?}: {worst}");
        }
    }
}

#[test]
fn nothing_outside_a_closed_room_is_lit() {
    let mut cap = Capturer::new().unwrap();
    let mut items = room(30, 4);
    items.push(block([0, -36, 0], [300, 2, 300]));
    items.push(point([12, -20, 9], 150));
    for eye in [
        Eye([0, 60, 110], [0, -20, 0]),
        Eye([110, 20, -40], [20, -30, 0]),
    ] {
        let [dark, lit, shadow] = three(&mut cap, eye, &items, 60);
        assert!(apart(&dark, &lit) > 40);
        assert!(apart(&dark, &shadow) <= 1, "{}", apart(&dark, &shadow));
    }
}

#[test]
fn a_wide_spot_casts_like_a_point_lamp_in_its_cone() {
    let mut cap = Capturer::new().unwrap();
    let eye = Eye([0, 110, 60], [0, 0, 0]);
    for outer in [61, 75, 89] {
        let items = [
            spot([0, 20, 0], [3, 0, 2], 150, outer),
            block([0, -1, 0], [300, 2, 300]),
            block([20, 10, 0], [2, 20, 10]),
        ];
        let pictures = three(&mut cap, eye, &items, 30);
        let green = |at: [i32; 3]| pictures.each_ref().map(|p| eye.green(p, at));
        let [dark, lit, shade] = green([27, 0, 0]);
        assert!(
            lit > dark + 20 && (shade - dark).abs() <= 1,
            "{dark} {lit} {shade}"
        );
        for beside in [[10, 0, 0], [-27, 0, 0], [0, 0, 27]] {
            let [_, lit, shade] = green(beside);
            assert!(
                (lit - shade).abs() <= 1,
                "{outer} {beside:?}: {lit} {shade}"
            );
        }
    }
}

#[test]
fn nothing_darkens_itself() {
    let mut cap = Capturer::new().unwrap();
    let thing = |pose: Pose3d, size: [i32; 3], shape| DrawItem3d::Primitive {
        pose,
        scale: Vec3Fx::new(
            Fx::ratio(size[0], 10),
            Fx::ratio(size[1], 10),
            Fx::ratio(size[2], 10),
        ),
        shape,
        material: grey(),
        cast_shadows: true,
    };
    let ramp = |degrees: i32| {
        let rot = QuatFx::from_axis_angle(Vec3Fx::Z, Angle::from_degrees(degrees));
        thing(
            Pose3d {
                rot,
                ..pose([0, 0, 0])
            },
            [50, 2, 50],
            Primitive3d::Box,
        )
    };
    let things = [
        block([0, -1, 0], [60, 2, 60]),
        ramp(50),
        ramp(-50),
        thing(pose([0, 0, 0]), [30; 3], Primitive3d::Sphere),
    ];
    for (k, thing) in things.iter().enumerate() {
        for (height, range) in [(25, 60), (45, 400), (200, 400)] {
            let eye = Eye([0, 70, 0], [0, 0, 0]);
            let items = [point([0, height, 0], range), thing.clone()];
            let [_, lit, shadow] = three(&mut cap, eye, &items, 8 + height / 2);
            let worst = apart(&lit, &shadow);
            assert!(worst <= 2, "thing {k} from {height}: {worst}");
        }
    }
}
