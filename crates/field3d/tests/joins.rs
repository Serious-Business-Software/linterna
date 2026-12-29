//! Shapes joined, blended, turned, scaled and made of something.

use field3d::Shape3;
use fixed::{Angle, Fx, QuatFx, Rng, Vec3Fx};

fn m(v: i32) -> Fx {
    Fx::from_int(v)
}

fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(m(x), m(y), m(z))
}

fn quarter(axis: Vec3Fx) -> QuatFx {
    QuatFx::from_axis_angle(axis, Angle::from_degrees(90))
}

fn near(a: Fx, b: Fx) -> bool {
    (a.0 - b.0).abs() <= 4
}

#[test]
fn sharp_joins_pick_one_of_the_two_distances() {
    let (a, b) = (Shape3::ball(m(3)), Shape3::ball(m(3)).at(v(4, 0, 0)));
    for x in -8..12 {
        let p = v(x, 1, 0);
        let (da, db) = (a.distance(p), b.distance(p));
        let both = |s: Shape3| s.distance(p);
        assert_eq!(both(a.clone().union(b.clone(), Fx::ZERO)), da.min(db));
        assert_eq!(both(a.clone().intersect(b.clone(), Fx::ZERO)), da.max(db));
        assert_eq!(
            both(a.clone().subtract(b.clone(), Fx::ZERO)),
            da.max(db.neg())
        );
    }
}

#[test]
fn a_blend_melts_the_seam_and_nothing_else() {
    let (a, b) = (
        Shape3::ball(m(2)).at(v(-2, 0, 0)),
        Shape3::ball(m(2)).at(v(2, 0, 0)),
    );
    let melted = a.clone().union(b.clone(), m(1));
    assert_eq!(
        melted.distance(Vec3Fx::ZERO),
        Fx::ratio(-1, 4),
        "a quarter of the blend at the seam"
    );
    assert_eq!(
        melted.distance(v(-6, 0, 0)),
        m(2),
        "far from the seam nothing changes"
    );
    let bitten = a.subtract(b, m(1));
    assert_eq!(
        bitten.distance(Vec3Fx::ZERO),
        Fx::ratio(1, 4),
        "and it takes as much from a rim"
    );
}

#[test]
fn each_point_is_made_of_the_nearer_part() {
    let ground = Shape3::ground(Fx::ZERO).made_of(1);
    let vein = Shape3::ball(m(2)).at(v(0, -5, 0)).made_of(7);
    let both = ground.clone().union(vein.clone(), Fx::ratio(1, 4));
    assert_eq!(
        both.material_at(v(0, -5, 0)),
        1,
        "the ground is more solid there"
    );
    assert_eq!(both.material_at(v(30, -1, 0)), 1);
    let hill = ground
        .clone()
        .union(Shape3::ball(m(4)).made_of(3), Fx::ZERO);
    assert_eq!(
        (hill.material_at(v(0, 3, 0)), hill.material_at(v(9, 1, 0))),
        (3, 1)
    );
    let hole = ground.subtract(vein, Fx::ZERO);
    assert_eq!(
        hole.material_at(v(0, -5, 0)),
        1,
        "a hole is not made of the drill"
    );
    assert_eq!(
        both.made_of(9).material_at(v(30, -1, 0)),
        9,
        "the whole shape so far"
    );
}

#[test]
fn a_vein_changes_what_the_ground_is_made_of_and_not_its_shape() {
    let ground = Shape3::ground(Fx::ZERO).made_of(1);
    let vein = Shape3::ball(m(2)).at(v(0, -5, 0)).made_of(7);
    let rich = ground.clone().inlay(vein);
    assert_eq!(
        (rich.material_at(v(0, -5, 0)), rich.material_at(v(0, -2, 0))),
        (7, 1)
    );
    for y in -9..4 {
        assert_eq!(rich.distance(v(0, y, 0)), ground.distance(v(0, y, 0)));
    }
}

#[test]
fn turning_and_scaling_move_the_surface() {
    let bar = Shape3::block(v(4, 1, 1), Fx::ZERO).at(v(2, 0, 0));
    let up = bar.clone().turned(quarter(Vec3Fx::Z));
    assert!(
        near(up.distance(v(0, 8, 0)), m(2)),
        "{:?}",
        up.distance(v(0, 8, 0))
    );
    assert!(near(up.distance(v(4, 2, 0)), m(3)));
    let line = Shape3::capsule(v(1, 0, 0), v(5, 0, 0), m(1)).turned(quarter(Vec3Fx::Z));
    assert!(near(line.distance(v(0, 9, 0)), m(3)));
    let wall = Shape3::ground(m(2)).turned(quarter(Vec3Fx::Z));
    assert!(
        near(wall.distance(v(-5, 70, 0)), m(3)),
        "{:?}",
        wall.distance(v(-5, 70, 0))
    );
    let half = Shape3::ball(m(4))
        .at(v(8, 0, 0))
        .union(bar, m(1))
        .scaled(Fx::ratio(1, 2));
    assert_eq!(half.distance(v(9, 0, 0)), m(3));
}

fn random_shape(r: &mut Rng, depth: u32) -> Shape3 {
    let point = |r: &mut Rng, most: i32| {
        Vec3Fx::new(
            r.range(-most, most).fx(),
            r.range(-most, most).fx(),
            r.range(-most, most).fx(),
        )
    };
    if depth == 0 {
        let (a, b) = (point(r, 6 << 16), point(r, 6 << 16));
        let size = Fx(r.range(1 << 12, 5 << 16));
        return match r.below(4) {
            0 => Shape3::ball(size),
            1 => Shape3::block(Vec3Fx::new(size, a.x.abs(), a.y.abs()), Fx(size.0 / 3)),
            2 => Shape3::capsule(a, b, size),
            _ => Shape3::ground(a.y),
        };
    }
    let (a, b) = (random_shape(r, depth - 1), random_shape(r, depth - 1));
    let blend = Fx(r.range(0, 2 << 16));
    let joined = match r.below(5) {
        0 => a.subtract(b, blend),
        1 => a.intersect(b, blend),
        2 => a.inlay(b),
        _ => a.union(b, blend),
    };
    let turn = QuatFx::from_axis_angle(point(r, 1 << 16), Angle(r.next_u32()));
    let scale = Fx(r.range(1 << 15, 1 << 17));
    joined.turned(turn).at(point(r, 8 << 16)).scaled(scale)
}

trait ToFx {
    fn fx(self) -> Fx;
}

impl ToFx for i32 {
    fn fx(self) -> Fx {
        Fx(self)
    }
}

#[test]
fn no_joined_shape_claims_to_be_farther_than_it_is() {
    let mut r = Rng::new(5);
    for round in 0..300 {
        let shape = random_shape(&mut r, 1 + round % 4);
        let slack = 4 + shape.node_count() as i32;
        for _ in 0..60 {
            let p = Vec3Fx::new(
                Fx(r.range(-30 << 16, 30 << 16)),
                Fx(r.range(-30 << 16, 30 << 16)),
                Fx(r.range(-30 << 16, 30 << 16)),
            );
            let reach = [4, 1 << 12, 6 << 16][r.below(3) as usize];
            let by = Vec3Fx::new(
                Fx(r.range(-reach, reach)),
                Fx(r.range(-reach, reach)),
                Fx(r.range(-reach, reach)),
            );
            let change = (shape.distance(p).0 - shape.distance(p.add(by)).0).abs();
            let moved = by.length().0;
            assert!(
                change <= moved + slack,
                "{shape:?} at {p:?} by {by:?}: {change} over {moved}"
            );
        }
    }
}

#[test]
fn a_joined_shape_can_be_written_down() {
    let shape = random_shape(&mut Rng::new(3), 3);
    let text = serde_json::to_string(&shape).unwrap();
    assert_eq!(serde_json::from_str::<Shape3>(&text).unwrap(), shape);
    let part = r#"{"part":{"solid":"ground","at":[0,0,0]}}"#;
    let join = r#"{"join":{"how":"union"}}"#;
    let read = |parts: &[&str]| serde_json::from_str::<Shape3>(&format!("[{}]", parts.join(",")));
    assert_eq!(read(&[part]).unwrap(), Shape3::ground(Fx::ZERO));
    assert!(read(&[part, part, join]).is_ok());
    for bad in [
        &[] as &[&str],
        &[join],
        &[part, join],
        &[part, part],
        &[part, join, part],
    ] {
        assert!(read(bad).is_err(), "{bad:?}");
    }
    let turned = r#"{"part":{"solid":"ground","at":[0,0,0],"turn":[1,2,3,4]}}"#;
    assert!(
        read(&[turned])
            .unwrap_err()
            .to_string()
            .contains("unit quaternion")
    );
}
