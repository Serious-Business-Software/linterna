//! The gatehouse sample: the gate goes up while it is wound, the gears never run into each other, and it can be seen.

use linterna::d3::{ShapeMesh3, Shapes3d};
use linterna::prelude::*;
use linterna::screenshot::Screenshots;
use samples::gatehouse::{Gatehouse, UP, arch, gate, gear};

fn wound(ticks: u32) -> Session<Gatehouse> {
    let mut session = Session::<Gatehouse>::new((), 1, 60).unwrap();
    let mut inputs = Inputs::default();
    inputs.players[0].axis = [1, 0];
    for _ in 0..ticks {
        session.step(&inputs);
    }
    session
}

fn mesh(shape: Shape3) -> ShapeMesh3 {
    shape.to_mesh(CellSize3::Eighth, Edges3::Sharp).unwrap()
}

#[test]
fn the_gate_goes_up_while_it_is_wound_and_falls_when_let_go() {
    let mut session = wound(UP + 20);
    assert_eq!(session.state().wound, UP);
    session.step(&Inputs::default());
    assert_eq!(session.state().wound, UP - 3);
}

#[test]
fn the_door_is_open_and_the_gate_fits_the_wall() {
    let m = |x, y, z| Vec3Fx::new(Fx::ratio(x, 1000), Fx::ratio(y, 1000), Fx::ratio(z, 1000));
    let (arch, gate) = (arch(), gate());
    assert!(arch.distance(m(0, 1500, 0)) > Fx::ONE);
    assert!(arch.distance(m(0, 4500, 0)) < Fx::ZERO);
    // The points of the bars end just above the ground.
    let low = mesh(gate).points.iter().map(|p| p.y).min().unwrap();
    assert!(
        (Fx::ratio(-1, 100)..Fx::ratio(1, 5)).contains(&low),
        "{low:?}"
    );
}

#[test]
fn the_teeth_of_the_gears_pass_each_other() {
    let (large, small) = (mesh(gear(16)), gear(8));
    // Both are twice their size and lie flat, 4.8 metres apart.
    let apart = Vec3Fx::new(Fx::ratio(48, 10), Fx::ZERO, Fx::ZERO);
    for step in 0..12_u32 {
        let turn = step * (u32::MAX / 16 / 12);
        let a = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_bits(turn));
        let back = (u32::MAX / 16).wrapping_sub(turn.wrapping_mul(2));
        let b = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_bits(back)).conjugate();
        for &p in &large.points {
            let deep = small.distance(b.rotate(a.rotate(p) - apart));
            assert!(deep > Fx::ratio(-1, 20), "{step}: {deep:?}");
        }
    }
}

#[test]
fn the_gate_can_be_seen_to_open() {
    if linterna::shapes_3d_here() == Shapes3d::Missing {
        return; // built without 3D
    }
    let mut shots = Screenshots::new().unwrap();
    let mut picture = |ticks| shots.image(&wound(ticks), [320, 200]).unwrap();
    let (shut, open) = (picture(0), picture(UP));
    let pairs = shut.pixels.chunks_exact(4).zip(open.pixels.chunks_exact(4));
    let changed = pairs.filter(|(a, b)| a != b).count();
    assert!(changed > 3000, "{changed}");
}
