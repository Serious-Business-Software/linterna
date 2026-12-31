//! Cloth that is pinned inside a collider, or that has nowhere to go, comes to rest (cloth contract, CLO-20 and CLO-23).

mod cloth_kit;

use cloth_kit::{apart, curtain, places, saved_points, still, vec};
use fixed::{Fx, Vec3Fx, WorldPos3};
use skel3d::{
    ClothCollider3d, ClothFeel3d, ClothRig3d, ClothState3d, ClothWorld3d, WorldCollider3d,
};

fn touchy() -> ClothFeel3d {
    ClothFeel3d {
        groups: 1,
        ..ClothFeel3d::cloak()
    }
}

fn capsule(key: u64, ends: [Vec3Fx; 2], radius: Fx) -> ClothCollider3d {
    let [from, to] = ends.map(|p| WorldPos3::ORIGIN.offset(p));
    let shape = WorldCollider3d {
        from,
        to,
        radius,
        groups: 1,
    };
    ClothCollider3d { key, shape }
}

/// The state and in which tick it came to rest, if it did.
fn settle(
    rows: u16,
    links: u16,
    colliders: &[ClothCollider3d],
    ticks: usize,
) -> (ClothState3d, Option<usize>) {
    let (rig, sheet) = curtain(rows, links, touchy());
    let cloth = ClothRig3d::new(&rig, 60, vec![sheet]).unwrap();
    let mut state = ClothState3d::new();
    let world = ClothWorld3d {
        colliders,
        ..ClothWorld3d::default()
    };
    for t in 0..ticks {
        let before = state.clone();
        cloth.step(&mut state, still(), &mut rig.setup_pose_eval(), world);
        if state == before {
            assert!(saved_points(&state).iter().all(|p| p[3..] == [0; 3]));
            return (state, Some(t));
        }
    }
    (state, None)
}

#[test]
fn a_strip_that_is_pinned_inside_a_sleeve_comes_to_rest() {
    // An arm lies across the top of the strip, whose pin is a little off its middle on either side, above or below.
    for (y, z) in [(100, 3), (100, -3), (103, 1), (97, -1), (105, 5), (92, 2)] {
        let arm = [vec(-50, y, z), vec(50, y, z)];
        let arm = [capsule(1, arm, Fx::ratio(3, 20))];
        let (state, rest) = settle(1, 4, &arm, 3_000);
        assert!(rest.is_some(), "{y} {z}");
        // It still hangs out of the arm further down.
        let at = places(&state);
        let middle = [0.0, f64::from(y) / 100.0, f64::from(z) / 100.0];
        assert!(apart(at[2], middle) > 0.24, "{at:?}");
    }
}

#[test]
fn a_way_from_a_pin_inside_is_kept_a_sixteenth_nearer_than_its_pin() {
    // The pin is 0.16 from the middle of a ball whose reach is 0.3, and the animation has the strip hang into the ball.
    let ball = [capsule(1, [vec(0, 84, 3); 2], Fx::ratio(1, 5))];
    let (state, rest) = settle(1, 3, &ball, 3_000);
    assert!(rest.is_some());
    let at = places(&state);
    let middle = [0.0, 0.84, 0.03];
    let near = (0..=100).map(|i| {
        let share = f64::from(i) / 100.0;
        let p = [0, 1, 2].map(|c| at[0][c] + (at[1][c] - at[0][c]) * share);
        apart(p, middle)
    });
    let near = near.fold(f64::MAX, f64::min);
    assert!((0.13..0.161).contains(&near), "{near}");
}

/// Numbers from `-most` to `most`.
struct Dice(u32);

impl Dice {
    fn roll(&mut self, most: i32) -> i32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as i32 % (2 * most + 1) - most
    }

    /// A capsule somewhere near a cloth whose middle is at `x`.
    fn capsule(&mut self, key: u64, x: i32) -> ClothCollider3d {
        let mut near = || vec(x + self.roll(20 + x), 60 + self.roll(50), self.roll(25));
        let ends = [near(), near()];
        capsule(key, ends, Fx::ratio(10 + self.roll(7), 100))
    }
}

#[test]
fn a_strip_comes_to_rest_on_each_of_a_hundred_capsules() {
    let mut dice = Dice(7);
    for i in 0..100 {
        let collider = [dice.capsule(0, 0)];
        assert!(settle(1, 4, &collider, 3_000).1.is_some(), "{i}");
    }
}

#[test]
fn a_sheet_comes_to_rest_among_nearly_all_of_a_hundred_sets_of_three_capsules() {
    // Not among all: where capsules squeeze a sheet or hold its pins, a part of it can tremble for ever. Of 1,000 such sets 39
    // did that, and of 1,000 single capsules 9.
    let mut dice = Dice(7);
    let mut never = Vec::new();
    for i in 0..100 {
        let colliders = [0, 1, 2].map(|key| dice.capsule(key, 20));
        if settle(3, 3, &colliders, 3_000).1.is_none() {
            never.push(i);
        }
    }
    assert!(never.len() <= 8, "{never:?}");
}
