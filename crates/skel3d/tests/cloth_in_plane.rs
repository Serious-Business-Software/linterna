//! A bar that lies exactly in the plane of a cloth lets go of it (cloth contract, CLO-18, where the two nearest points are one).

mod cloth_kit;

use cloth_kit::{at, curtain, places, still, units, vec};
use fixed::{Fx, Vec3Fx};
use game::d3::Pose3d;
use skel3d::{
    ClothCollider3d, ClothFeel3d, ClothRig3d, ClothState3d, ClothWorld3d, WorldCollider3d,
};

type P = [f64; 3];

const ROWS: u16 = 3;
const LINKS: u16 = 3;

/// A cloth that no `back` holds, with this `out` for all of its rows, after a run with a bar from one end to the other.
fn run(out: Vec3Fx, bar: [Vec3Fx; 2], ticks: i32, roots: impl Fn(i32) -> Pose3d) -> ClothState3d {
    let feel = ClothFeel3d {
        gravity: Fx::from_int(5),
        radius: Fx::ratio(1, 10),
        groups: 1,
        back: [Fx::from_int(9); 2],
        ..ClothFeel3d::cloak()
    };
    let (rig, mut sheet) = curtain(ROWS, LINKS, feel);
    sheet.rows.iter_mut().for_each(|r| r.out = out);
    let cloth = ClothRig3d::new(&rig, 60, vec![sheet]).unwrap();
    let mut state = ClothState3d::new();
    for t in 0..ticks {
        let root = roots(t);
        // The bar goes with the character.
        let [from, to] = bar.map(|p| root.pos.offset(p));
        let shape = WorldCollider3d {
            from,
            to,
            radius: Fx::ratio(1, 10),
            groups: 1,
        };
        let world = ClothWorld3d {
            colliders: &[ClothCollider3d { key: 1, shape }],
            ..ClothWorld3d::default()
        };
        cloth.step(&mut state, root, &mut rig.setup_pose_eval(), world);
    }
    state
}

/// How near the ways along the rows are to the bar, tried at many places of both.
fn nearest(state: &ClothState3d, bar: [Vec3Fx; 2]) -> f64 {
    let points = places(state);
    let [from, to] = bar.map(units);
    let on = |a: P, b: P, i: u32| {
        let share = f64::from(i) / 100.0;
        [0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * share)
    };
    let mut least = f64::MAX;
    for row in points.chunks(usize::from(LINKS) + 1) {
        for way in row.windows(2) {
            for i in 0..=100 {
                for j in 0..=100 {
                    let far = cloth_kit::apart(on(way[0], way[1], i), on(from, to, j));
                    least = least.min(far);
                }
            }
        }
    }
    least
}

/// Bars in the plane of the cloth, across the rows and aslant.
fn bars() -> [[Vec3Fx; 2]; 3] {
    [
        [vec(-60, 55, 0), vec(100, 55, 0)],
        [vec(-60, 30, 0), vec(100, 75, 0)],
        [vec(-60, 90, 0), vec(100, 35, 0)],
    ]
}

#[test]
fn a_cloth_that_falls_along_itself_gets_off_a_bar_in_its_plane() {
    for bar in bars() {
        for side in [1, -1] {
            let state = run(vec(0, 0, side), bar, 600, |_| still());
            let near = nearest(&state, bar);
            assert!(near > 0.18, "{near}");
            // It leaves to the side that `out` says, since nothing else tells the two apart. It may then swing over its pins.
            let first = places(&run(vec(0, 0, side), bar, 1, |_| still()));
            let most = |s: f64| first.iter().map(|p| p[2] * s).fold(0.0, f64::max);
            let [to, fro] = [f64::from(side), f64::from(-side)].map(most);
            assert!(to > 0.1 && fro < 0.01, "{to} {fro}");
        }
    }
}

#[test]
fn a_cloth_that_was_slid_along_itself_gets_off_a_bar_in_its_plane() {
    for bar in bars() {
        // Up, down and to the sides, always in the plane.
        let slide = |t: i32| at(vec(3 * t.min(40), 2 * (t % 20 - 10).abs(), 0), 0);
        let state = run(Vec3Fx::Z, bar, 600, slide);
        let near = nearest(&state, bar);
        assert!(near > 0.18, "{near}");
    }
}

#[test]
fn a_bar_through_the_sheet_sends_a_row_the_way_that_out_leads() {
    // The bar runs through the first row, square to the sheet, and the row falls along itself.
    let bar = [vec(0, 85, -60), vec(0, 85, 60)];
    for side in [1, -1] {
        let state = run(vec(side, 0, 0), bar, 600, |_| still());
        let first = places(&state)[1][0] * f64::from(side);
        assert!(first > 0.0, "{first}");
    }
}
