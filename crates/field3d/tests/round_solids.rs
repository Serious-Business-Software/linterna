//! Cylinders, cones and rings: known distances, the rule that keeps skipping safe, their box and their form in a file.

use field3d::Shape3;
use fixed::{Aabb3, Angle, Fx, QuatFx, Rng, Vec3Fx};

fn m(v: i32) -> Fx {
    Fx::from_int(v)
}

fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(m(x), m(y), m(z))
}

fn near(a: Fx, b: Fx) -> bool {
    (a.0 - b.0).abs() <= 4
}

#[test]
fn a_cylinder_knows_its_side_its_ends_and_its_rim() {
    let drum = Shape3::cylinder(m(3), m(2));
    assert_eq!(drum.distance(Vec3Fx::ZERO), m(-2), "the nearest end");
    assert_eq!(drum.distance(v(0, 6, 0)), m(4), "over an end");
    assert_eq!(drum.distance(v(-6, 0, 8)), m(7), "beside it");
    assert_eq!(drum.distance(v(6, -6, 0)), m(5), "off the rim");
}

#[test]
fn a_cone_stands_on_the_zero_point() {
    let cone = Shape3::cone(m(3), m(4));
    assert_eq!(cone.distance(v(0, 9, 0)), m(5), "over the tip");
    assert_eq!(cone.distance(v(1, -2, 0)), m(2), "under the base");
    assert_eq!(cone.distance(v(6, -4, 0)), m(5), "off the rim");
    // The zero point is the middle of the base, so it lies on the surface.
    assert!(near(cone.distance(Vec3Fx::ZERO), Fx::ZERO));
    // One up on the axis the base is nearest, three up the side: 1 * 3 / 5.
    assert!(near(cone.distance(v(0, 1, 0)), m(-1)));
    assert!(near(cone.distance(v(0, 3, 0)), Fx::ratio(-3, 5)));
    // Straight out from the middle of the side: (1.5, 2) and five times (0.8, 0.6).
    let out = Vec3Fx::new(Fx::ratio(11, 2), m(5), Fx::ZERO);
    assert!(near(cone.distance(out), m(5)), "{:?}", cone.distance(out));
}

#[test]
fn a_torus_is_a_ring_that_lies_flat() {
    let ring = Shape3::torus(m(5), m(1));
    assert_eq!(ring.distance(v(3, 0, 4)), m(-1), "the middle of the tube");
    assert_eq!(ring.distance(Vec3Fx::ZERO), m(4), "the hole is open");
    assert_eq!(ring.distance(v(-8, 4, 0)), m(4));
}

#[test]
fn sizes_below_zero_leave_nothing_solid() {
    for shape in [
        Shape3::cylinder(m(-1), m(2)),
        Shape3::cylinder(m(2), m(-1)),
        Shape3::cone(m(-1), m(3)),
        Shape3::cone(m(3), m(-1)),
        Shape3::torus(m(4), m(-1)),
    ] {
        for y in -3..4 {
            assert!(shape.distance(v(0, y, 0)) >= Fx::ZERO, "{shape:?} at {y}");
            assert!(shape.distance(v(4, y, 0)) >= Fx::ZERO, "{shape:?} at {y}");
        }
    }
}

fn point(r: &mut Rng, most: i32) -> Vec3Fx {
    let [x, y, z] = [0; 3].map(|_| Fx(r.range(-most, most)));
    Vec3Fx::new(x, y, z)
}

fn round_shapes(r: &mut Rng) -> [Shape3; 3] {
    let most = [200, 1 << 14, 6 << 16][r.below(3) as usize];
    let mut size = || Fx(r.range(0, most));
    let shapes = [
        Shape3::cylinder(size(), size()),
        Shape3::cone(size(), size()),
        Shape3::torus(size(), size()),
    ];
    let turn = QuatFx::from_axis_angle(point(r, 1 << 16), Angle(r.next_u32()));
    let at = point(r, 9 << 16);
    shapes.map(|s| s.turned(turn).at(at))
}

#[test]
fn no_round_solid_claims_to_be_farther_than_it_is() {
    let mut r = Rng::new(17);
    for _ in 0..6_000 {
        let shapes = round_shapes(&mut r);
        let p = point(&mut r, 30 << 16);
        for reach in [3, 1 << 12, 8 << 16] {
            let q = p.add(point(&mut r, reach));
            let moved = p.sub(q).length().0;
            for s in &shapes {
                let change = (s.distance(p).0 - s.distance(q).0).abs();
                // One more than for a solid that does not turn: turning a point rounds too.
                assert!(
                    change <= moved + 5,
                    "{s:?} from {p:?} to {q:?}: {change} over {moved}"
                );
            }
        }
    }
}

#[test]
fn nothing_solid_is_outside_the_box() {
    let bounds = |min, max| Some(Aabb3 { min, max });
    assert_eq!(
        Shape3::cylinder(m(3), m(2)).bounds(),
        bounds(v(-3, -2, -3), v(3, 2, 3))
    );
    assert_eq!(
        Shape3::cone(m(3), m(5)).at(v(1, 1, 1)).bounds(),
        bounds(v(-2, 1, -2), v(4, 6, 4))
    );
    assert_eq!(
        Shape3::torus(m(5), m(1)).bounds(),
        bounds(v(-6, -1, -6), v(6, 1, 6))
    );
    let (mut r, mut inside) = (Rng::new(23), 0);
    for _ in 0..3_000 {
        for shape in round_shapes(&mut r) {
            let held = shape.bounds().unwrap();
            for _ in 0..10 {
                let p = held.center().add(point(&mut r, 6 << 16));
                if shape.distance(p) < Fx::ZERO {
                    inside += 1;
                    assert!(held.contains(p), "{shape:?} is solid at {p:?}");
                }
            }
        }
    }
    assert!(inside > 1_000, "only {inside} points were inside a shape");
}

#[test]
fn the_ends_of_the_number_range_are_safe() {
    let (low, high) = (Fx(i32::MIN), Fx(i32::MAX));
    for s in [
        Shape3::cylinder(high, high),
        Shape3::cone(high, high),
        Shape3::cone(Fx(1), high),
        Shape3::cone(high, Fx(1)),
        Shape3::torus(high, high),
    ] {
        for p in [
            Vec3Fx::splat(low),
            Vec3Fx::splat(high),
            Vec3Fx::ZERO,
            Vec3Fx::new(low, high, Fx::ZERO),
        ] {
            s.distance(p);
            s.clone().at(p).bounds();
        }
    }
}

#[test]
fn round_solids_grow_and_can_be_written_down() {
    let all = Shape3::cylinder(m(1), m(2))
        .union(Shape3::cone(m(2), m(3)), Fx::ZERO)
        .union(Shape3::torus(m(4), m(1)), Fx::ZERO);
    let twice = Shape3::cylinder(m(2), m(4))
        .union(Shape3::cone(m(4), m(6)), Fx::ZERO)
        .union(Shape3::torus(m(8), m(2)), Fx::ZERO);
    assert_eq!(all.clone().scaled(m(2)), twice);
    let text = serde_json::to_string(&all).unwrap();
    assert_eq!(serde_json::from_str::<Shape3>(&text).unwrap(), all);
    assert!(
        text.contains(r#"{"cone":{"radius":131072,"height":196608}}"#),
        "raw integers: {text}"
    );
}
