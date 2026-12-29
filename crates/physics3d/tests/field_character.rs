//! A character on ground that is dug and filled in around it.

mod on_ground;

use field3d::{FieldEdit3, Shape3};
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use on_ground::*;
use physics3d::{
    Body3dId, BodyKind3d, Character3dConfig, Character3dState, CollisionFilter, FixedPhysics3d,
    Physics3dBackend, Pose3, move_character_3d,
};

struct Walker {
    state: Character3dState,
    falls: Fx,
}

impl Walker {
    fn new(from: Vec3Fx) -> Walker {
        let state = Character3dState::new(WorldPos3::ORIGIN.offset(from));
        Walker {
            state,
            falls: Fx::ZERO,
        }
    }

    fn place(&self) -> Vec3Fx {
        WorldPos3::ORIGIN.delta_to(self.state.position)
    }

    /// One tick with a walk of so many millimetres along X and gravity.
    fn walk(&mut self, w: &FixedPhysics3d, x: i32) {
        let config = Character3dConfig {
            half_height: mm(500),
            radius: mm(400),
            max_slope: Angle::from_bits(1 << 29),
            max_step_height: mm(300),
            snap_down: mm(150),
            skin_width: mm(10),
        };
        self.falls = if self.state.grounded && self.falls <= Fx::ZERO {
            mm(-3)
        } else {
            self.falls - mm(3)
        };
        let by = Vec3Fx::new(mm(x), self.falls, Fx::ZERO);
        move_character_3d(w, &config, &mut self.state, by, CollisionFilter::ALL);
    }
}

fn edit(w: &mut FixedPhysics3d, ground: Body3dId, edit: FieldEdit3) {
    w.edit_field(ground, &edit).unwrap();
}

/// Walks, jumps and stands on a floor at this height, and says whether it could.
fn is_well(w: &FixedPhysics3d, walker: &mut Walker, floor: i32) {
    for _ in 0..30 {
        walker.walk(w, 0);
    }
    let before = walker.place();
    assert!(walker.state.grounded, "{:?}", walker.state);
    near(before, Vec3Fx::new(before.x, mm(floor + 910), before.z), 30);
    walker.walk(w, 0);
    near(walker.place(), before, 1);
    for _ in 0..20 {
        walker.walk(w, 50);
    }
    let after = walker.place();
    near(after, before.add(at(1000, 0, 0)), 40);
    walker.falls = mm(60);
    for _ in 0..10 {
        walker.walk(w, 0);
    }
    assert!(walker.place().y > after.y + mm(300), "{:?}", walker.place());
}

#[test]
fn it_walks_over_the_ground_and_down_into_a_hole() {
    let mut w = world();
    let soil = w.add_field(flat(), mm(600)).unwrap();
    let hole = Shape3::block(at(1500, 1000, 1500), Fx::ZERO).at(at(3000, 0, 0));
    edit(&mut w, soil, FieldEdit3::carve(hole));
    let mut walker = Walker::new(at(-1000, 1000, 0));
    is_well(&w, &mut walker, 0);
    for _ in 0..60 {
        walker.walk(&w, 50);
    }
    is_well(&w, &mut walker, -1000);
}

#[test]
fn soil_under_and_over_it_lifts_it() {
    let mut w = world();
    let soil = w.add_field(flat(), mm(600)).unwrap();
    let mut walker = Walker::new(at(-2000, 950, 0));
    is_well(&w, &mut walker, 0);
    // To the knees, and then over the head.
    let mut floor = 0;
    for more in [250, 500, 2500] {
        let heap = Shape3::block(at(7000, more, 7000), Fx::ZERO).at(at(0, floor, 0));
        edit(&mut w, soil, FieldEdit3::fill(heap));
        floor += more;
        for _ in 0..40 {
            let before = walker.place();
            walker.walk(&w, 0);
            let up = walker.place().sub(before);
            assert!(up.length() < mm(230), "{up:?}");
            // It never gets deeper than it was, on the floor before this heap.
            let low = mm(floor - more + 890);
            assert!(walker.place().y >= low, "{:?}", walker.place());
        }
        is_well(&w, &mut walker, floor);
        walker.state.position = walker.state.position.offset(at(-1000, 0, 0));
    }
}

#[test]
fn it_is_not_pushed_into_another_body() {
    let mut w = world();
    let soil = w.add_field(flat(), mm(600)).unwrap();
    let above = Pose3 {
        position: WorldPos3::ORIGIN.offset(at(0, 2500, 0)),
        rotation: QuatFx::IDENTITY,
    };
    body(&mut w, BodyKind3d::Static, cube(500), above);
    let mut walker = Walker::new(at(0, 910, 0));
    let heap = Shape3::block(at(3000, 1000, 3000), Fx::ZERO);
    edit(&mut w, soil, FieldEdit3::fill(heap));
    for _ in 0..60 {
        walker.walk(&w, 0);
        // The top of its head stays under the block.
        assert!(
            walker.place().y + mm(900) <= mm(2005),
            "{:?}",
            walker.place()
        );
    }
}

#[test]
fn nothing_is_pushed_where_there_is_no_ground() {
    let w = world();
    let pose = Pose3::default();
    let out = |w: &FixedPhysics3d| {
        Physics3dBackend::field_push_out(w, &capsule(), pose, CollisionFilter::ALL, m(1))
    };
    assert_eq!(out(&w), None);
    let mut w = w;
    w.add_field(flat(), mm(600)).unwrap();
    near(out(&w).unwrap(), at(0, 900, 0), 5);
}
