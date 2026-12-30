//! Shapes made rounder and larger, and shapes made hollow.

use field3d::{CellSize3, Field3, FieldDef3, FieldEdit3, Shape3};
use fixed::{Angle, Fx, QuatFx, Rng, Vec3Fx, WorldPos3};

fn m(v: i32) -> Fx {
    Fx::from_int(v)
}

fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(m(x), m(y), m(z))
}

fn point(r: &mut Rng, most: i32) -> Vec3Fx {
    let [x, y, z] = [0; 3].map(|_| Fx(r.range(-most, most)));
    Vec3Fx::new(x, y, z)
}

#[test]
fn a_grown_block_is_larger_and_round_at_its_corners() {
    let block = Shape3::block(v(2, 2, 2), Fx::ZERO).grown(m(1));
    assert_eq!(block.distance(v(5, 0, 0)), m(2));
    let round = Shape3::block(v(3, 3, 3), m(1));
    for p in [v(5, 5, 5), v(4, 5, 0), v(0, 9, 1)] {
        assert_eq!(block.distance(p), round.distance(p));
    }
    let same = Shape3::ball(m(2)).grown(m(-1));
    assert_eq!(same.distance(v(3, 0, 0)), m(1), "never smaller");
}

#[test]
fn a_shell_is_hollow_and_as_large_as_before() {
    let ball = Shape3::ball(m(5));
    let hollow = ball.clone().shell(m(1));
    assert_eq!(hollow.distance(v(7, 0, 0)), m(2), "outside nothing changes");
    assert_eq!(
        hollow.distance(Vec3Fx::new(Fx::ratio(9, 2), Fx::ZERO, Fx::ZERO)),
        Fx::ratio(-1, 2),
        "the middle of the wall"
    );
    assert_eq!(hollow.distance(Vec3Fx::ZERO), m(4), "air inside");
    assert_eq!(hollow.bounds(), ball.clone().bounds());
    for y in -6..7 {
        let gone = ball.clone().shell(m(-1)).distance(v(0, y, 0));
        assert!(gone >= Fx::ZERO, "a wall of nothing is nothing");
    }
}

fn random_shape(r: &mut Rng, depth: u32) -> Shape3 {
    let size = Fx(r.range(1 << 12, 4 << 16));
    if depth == 0 {
        let (a, b) = (point(r, 4 << 16), point(r, 4 << 16));
        return match r.below(6) {
            0 => Shape3::ball(size),
            1 => Shape3::block(Vec3Fx::new(size, a.x.abs(), a.y.abs()), Fx::ZERO),
            2 => Shape3::capsule(a, b, size),
            3 => Shape3::cylinder(size, a.x.abs()),
            4 => Shape3::cone(size, a.x.abs()),
            _ => Shape3::torus(size, Fx(size.0 / 4)),
        };
    }
    let (a, b) = (random_shape(r, depth - 1), random_shape(r, depth - 1));
    let blend = Fx(r.range(0, 2 << 16));
    let joined = match r.below(5) {
        0 => a.subtract(b, blend),
        1 | 2 => a.intersect(b, blend),
        _ => a.union(b, blend),
    };
    let changed = match r.below(3) {
        0 => joined.grown(Fx(size.0 / 2)),
        1 => joined.shell(Fx(size.0 / 2)),
        _ => joined,
    };
    let turn = QuatFx::from_axis_angle(point(r, 1 << 16), Angle(r.next_u32()));
    let scale = Fx(r.range(1 << 15, 3 << 15));
    changed.turned(turn).at(point(r, 3 << 16)).scaled(scale)
}

#[test]
fn no_changed_shape_claims_to_be_farther_than_it_is() {
    let mut r = Rng::new(37);
    for round in 0..400 {
        let shape = random_shape(&mut r, 1 + round % 4);
        let slack = 5 + shape.node_count() as i32;
        for _ in 0..60 {
            let p = point(&mut r, 20 << 16);
            let reach = [4, 1 << 12, 6 << 16][r.below(3) as usize];
            let by = point(&mut r, reach);
            let change = (shape.distance(p).0 - shape.distance(p.add(by)).0).abs();
            assert!(
                change <= by.length().0 + slack,
                "{shape:?} at {p:?} by {by:?}: {change}"
            );
        }
    }
}

/// Also where a sharp rim melts into something: near the rim the formula says less than the true distance, so a blend
/// or a growth reaches farther there than its own width.
#[test]
fn nothing_solid_is_outside_the_box() {
    let (mut r, mut inside) = (Rng::new(41), 0);
    for round in 0..3_000 {
        let shape = random_shape(&mut r, 1 + round % 3);
        let held = shape.bounds().unwrap();
        let half = held.half_extents();
        for _ in 0..80 {
            // Close to the box, where solid ground outside would be.
            let most = half.x.max(half.y).max(half.z).0 + (1 << 16);
            let p = held.center().add(point(&mut r, most));
            if shape.distance(p) < Fx::ZERO {
                inside += 1;
                assert!(
                    held.contains(p),
                    "{shape:?} is solid at {p:?}, not in {held:?}"
                );
            }
        }
    }
    assert!(inside > 1_000, "only {inside} points were inside a shape");
}

#[test]
fn a_thin_rim_that_grows_stays_in_its_box() {
    // Two large balls that share a flat lens: its rim is sharp, and growing it by one moves the rim much farther out.
    let lens = Shape3::ball(m(10)).at(v(0, 9, 0));
    let lens = lens.intersect(Shape3::ball(m(10)).at(v(0, -9, 0)), Fx::ZERO);
    let rim = v(6, 0, 0);
    let grown = lens.clone().grown(m(1));
    assert!(grown.distance(rim) < Fx::ZERO);
    assert!(grown.bounds().unwrap().contains(rim));
    let melted = lens.clone().union(lens, m(4));
    assert!(melted.distance(rim) < Fx::ZERO);
    assert!(melted.bounds().unwrap().contains(rim));
}

/// The ground skips what cannot matter, and an edit asks the box: both must know the new nodes.
#[test]
fn ground_and_edits_take_changed_shapes() {
    let def = |base: Shape3| FieldDef3 {
        cell: CellSize3::Quarter,
        samples: [64, 64, 64],
        origin: WorldPos3::from_units(m(-8), m(-8), m(-8)),
        base,
        edited_chunks: 64,
    };
    let house = Shape3::block(v(4, 3, 5), Fx::ZERO)
        .union(Shape3::ball(m(3)).at(v(3, 2, 0)).made_of(3), Fx::ONE)
        .grown(Fx::ratio(1, 2))
        .shell(m(1));
    let field = Field3::new(def(house.clone())).unwrap();
    let mut dug = Field3::new(def(Shape3::ball(Fx::ZERO).at(v(-900, 0, 0)))).unwrap();
    dug.edit(&FieldEdit3::fill(house.clone())).unwrap();
    let mut seen = [0; 2];
    for i in 0..60 * 60 * 60 {
        let at = [1 + i % 60, 1 + i / 60 % 60, 1 + i / 3600];
        let p = at.map(|c| Fx((c << 14) - (8 << 16)));
        let d = house.distance(Vec3Fx::new(p[0], p[1], p[2]));
        let want = ((d.0 + 128) >> 8).clamp(-127, 127) as i8;
        assert_eq!(field.sample(at).unwrap().0, want, "at {at:?}");
        assert_eq!(dug.sample(at).unwrap().0, want, "filled, at {at:?}");
        seen[usize::from(want < 0)] += 1;
    }
    assert!(seen[0] > 1_000 && seen[1] > 1_000, "{seen:?}");
}

#[test]
fn a_changed_shape_grows_and_can_be_written_down() {
    let one = Shape3::ball(m(2)).grown(m(1)).shell(m(1));
    let two = Shape3::ball(m(4)).grown(m(2)).shell(m(2));
    assert_eq!(one.clone().scaled(m(2)), two);
    assert_eq!(one.node_count(), 3);
    let text = serde_json::to_string(&one).unwrap();
    assert_eq!(serde_json::from_str::<Shape3>(&text).unwrap(), one);
    let below =
        r#"[{"part":{"solid":{"ball":{"radius":65536}},"at":[0,0,0]}},{"grown":{"by":-9}}]"#;
    let read = serde_json::from_str::<Shape3>(below).unwrap();
    assert_eq!(read, Shape3::ball(m(1)).grown(Fx::ZERO), "none below zero");
    assert!(serde_json::from_str::<Shape3>(r#"[{"shell":{"wall":9}}]"#).is_err());
}
