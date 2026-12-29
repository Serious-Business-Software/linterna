//! A dug scene has the same hash on every machine. If this fails after a change to the ground or its contacts, old saves
//! and replays of games that dig play differently: that is a decision, not an accident.

mod on_ground;

use field3d::{FieldEdit3, Shape3};
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use on_ground::*;
use physics3d::{Character3dConfig, Character3dState, CollisionFilter, move_character_3d};

#[test]
fn a_dug_scene_is_the_same_everywhere() {
    let mut w = world();
    let soil = w.add_field(flat(), mm(600)).unwrap();
    let turn = |bits| {
        QuatFx::from_axis_angle(
            at(300, 900, 200).normalize_or_zero(),
            Angle::from_bits(bits),
        )
    };
    drop(&mut w, cube(400), at(1000, 700, 100), turn(1 << 28));
    drop(&mut w, ball(300), at(-900, 900, 300), QuatFx::IDENTITY);
    drop(&mut w, capsule(), at(200, 2500, -900), turn(3 << 27));
    shoot(&mut w, ball(100), at(-5000, 1500, 0), at(40_000, -9000, 0));
    let config = Character3dConfig {
        half_height: mm(500),
        radius: mm(400),
        max_slope: Angle::from_bits(1 << 29),
        max_step_height: mm(300),
        snap_down: mm(150),
        skin_width: mm(10),
    };
    let start = WorldPos3::ORIGIN.offset(at(-3000, 1000, 0));
    let mut walker = Character3dState::new(start);
    for tick in 0..200 {
        let place = at(tick * 12 - 1200, tick % 7 * 40 - 300, 0);
        let shape = Shape3::ball(mm(700)).at(place);
        let edit = match tick % 40 {
            0..10 => Some(FieldEdit3::carve(shape)),
            30 => Some(FieldEdit3::fill(shape)),
            _ => None,
        };
        if let Some(edit) = edit {
            w.edit_field(soil, &edit).unwrap();
        }
        let by = Vec3Fx::new(mm(25), mm(-60), Fx::ZERO);
        move_character_3d(&w, &config, &mut walker, by, CollisionFilter::ALL);
        w.step_world();
    }
    let mut h = game::StateHasher::new();
    w.hash_world(&mut h);
    walker.hash_into(&mut h);
    assert_eq!(h.finish().to_hex(), "babe2e20f3cb0c1b");
}
