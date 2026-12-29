//! What an edit tells: how much of each material came and went, and where.

use field3d::{CellSize3, Field3, FieldDef3, FieldEdit3, Shape3};
use fixed::{Fx, Vec3Fx, WorldPos3};

fn m(v: i32) -> Fx {
    Fx::from_int(v)
}

fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(m(x), m(y), m(z))
}

/// Halfway between two samples, so that no sample lies exactly on a side.
fn eighth(n: i32) -> Fx {
    Fx::ratio(n, 8)
}

fn field(cell: CellSize3) -> Field3 {
    let deep = Shape3::ground(eighth(-9)).made_of(6);
    Field3::new(FieldDef3 {
        cell,
        samples: [64, 32, 48],
        origin: WorldPos3::from_units(m(-8), m(-4), m(-6)),
        base: Shape3::ground(eighth(9)).made_of(1).inlay(deep),
        edited_chunks: 500,
    })
    .unwrap()
}

#[test]
fn a_hole_tells_how_much_of_each_material_is_gone() {
    let mut dug = field(CellSize3::Quarter);
    let ball = Shape3::ball(m(2))
        .at(Vec3Fx::new(m(0), eighth(-9), m(0)))
        .made_of(4);
    let done = dug.edit(&FieldEdit3::carve(ball)).unwrap();
    let half_ball = Fx::ratio(1_676, 100); // 2/3 pi 2^3
    for material in [1, 6] {
        let got = done.taken(material);
        assert!(
            (got.0 - half_ball.0).abs() < half_ball.0 / 20,
            "{material}: {got:?}"
        );
    }
    assert_eq!(
        (done.taken(4), done.added(1), done.added(4)),
        (Fx::ZERO, Fx::ZERO, Fx::ZERO)
    );
}

#[test]
fn an_addition_and_a_coat_of_paint_tell_the_same_volume() {
    let mut dug = field(CellSize3::Quarter);
    let block =
        Shape3::block(v(1, 1, 1), Fx::ZERO).at(Vec3Fx::new(eighth(1), eighth(17), eighth(1)));
    let done = dug
        .edit(&FieldEdit3::fill(block.clone().made_of(9)))
        .unwrap();
    assert_eq!(
        (done.added(9), done.taken(1)),
        (m(8), Fx::ZERO),
        "a block of two metres on the ground"
    );
    let done = dug
        .edit(&FieldEdit3::paint(block.clone().made_of(3)))
        .unwrap();
    assert_eq!((done.taken(9), done.added(3)), (m(8), m(8)));
    let again = dug.edit(&FieldEdit3::paint(block.made_of(3))).unwrap();
    assert_eq!((again.added(3), again.bounds), (Fx::ZERO, None));
}

#[test]
fn the_box_holds_the_hole_and_little_more() {
    let mut dug = field(CellSize3::Quarter);
    let bounds = dug
        .edit(&FieldEdit3::carve(Shape3::ball(m(2))))
        .unwrap()
        .bounds
        .unwrap();
    assert!(bounds.contains(v(-2, -2, -2)) && bounds.contains(v(2, 1, 2)));
    for out in [v(-3, 0, 0), v(0, 0, 3), v(0, -3, 0)] {
        assert!(!bounds.contains(out), "{out:?} is in {bounds:?}");
    }
}

#[test]
fn the_largest_volumes_do_not_wrap() {
    let mut dug = field(CellSize3::One);
    let done = dug
        .edit(&FieldEdit3::carve(Shape3::ground(m(100))))
        .unwrap();
    // 62 by 46 metres, from the second layer of samples at -3 up to -2 and from -1 up to 1.
    assert_eq!(
        (done.taken(6), done.taken(1)),
        (m(62 * 46 * 2), m(62 * 46 * 3))
    );
}
