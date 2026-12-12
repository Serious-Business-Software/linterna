//! SA-11a (shapes and maps contract, fixed rules 1 and 8): `mass_properties` rounds area, mass,
//! centroid and inertia once each from exact sums, and its inertia overflows `Fx` just past a
//! 21-unit square at density 1; `geom::mul_round_div` rounds a product wider than `i128` once.
//! Test 26 covers the same limit again with `fracture` in SA-11b.

use geom::{GeomError, mul_round_div, round_div};
use physics::split::{MassProperties, mass_properties};
use physics::*;

fn units(v: i32) -> Fx {
    Fx::from_int(v)
}

fn frac(n: i32, d: i32) -> Fx {
    units(n).div(units(d))
}

fn square_of(side: Fx) -> ConvexShape {
    ConvexShape::Box {
        half_extents: Vec2Fx::new(side.div(units(2)), side.div(units(2))),
    }
}

#[test]
fn mass_properties_round_once_and_overflow_inertia() {
    // Wide rounding agrees with `round_div` where both fit, and keeps going where `i128` cannot.
    for (a, b, d) in [
        (7, 3, 2),
        (-7, 3, 2),
        (5, 1, 2),
        (-5, 1, 2),
        (1, 1, 3),
        (-1, 1, 3),
        (0, 9, 4),
    ] {
        assert_eq!(
            mul_round_div(a, b, d),
            round_div(a * b, d),
            "{a} * {b} / {d}"
        );
    }
    let big = 1i128 << 100;
    assert_eq!(mul_round_div(big, big, big), Ok(big));
    assert_eq!(mul_round_div(big, -big, big << 20), Ok(-(1 << 80)));
    assert_eq!(mul_round_div(3 * big, big, 2 * big), Ok(3 * (1 << 99)));
    assert_eq!(mul_round_div(big, big, 1), Err(GeomError::OutOfRange));
    assert_eq!(mul_round_div(1, 1, 0), Err(GeomError::OutOfRange));

    // A 4 by 2 box at density 1/2, turned a quarter and offset: its centroid is the offset.
    let props = mass_properties(
        &ConvexShape::Box {
            half_extents: Vec2Fx::new(units(2), units(1)),
        },
        LocalPose {
            offset: Vec2Fx::new(units(1), frac(1, 2)),
            rotation: Angle(0x4000_0000),
        },
        frac(1, 2),
    )
    .unwrap();
    let MassProperties {
        area_raw,
        mass,
        centroid,
        inertia,
    } = props;
    assert_eq!(
        (area_raw, mass, centroid),
        (8 << 32, units(4), Vec2Fx::new(units(1), frac(1, 2)))
    );
    // m (w^2 + h^2) / 12 = 4 (16 + 4) / 12 = 6.667 units, 436,906.67 raw, nearest 436,907.
    assert_eq!(inertia.raw(), 436_907);

    // An off-centre right triangle: centroid at a third, inertia about it.
    let triangle = ConvexShape::Polygon {
        vertices: vec![
            Vec2Fx::ZERO,
            Vec2Fx::new(units(3), Fx::ZERO),
            Vec2Fx::new(Fx::ZERO, units(3)),
        ],
    };
    let props = mass_properties(&triangle, LocalPose::default(), Fx::ONE).unwrap();
    assert_eq!(props.centroid, Vec2Fx::new(Fx::ONE, Fx::ONE));
    assert_eq!(props.mass, frac(9, 2));
    // About its centroid a right triangle with legs a has a^4 / 18 = 4.5 units^4.
    assert_eq!(props.inertia, frac(9, 2));

    // The inertia of a square at density 1 is s^4 / 6: fine at 21 units, past `Fx` just after.
    let fits = mass_properties(&square_of(units(21)), LocalPose::default(), Fx::ONE).unwrap();
    assert_eq!(fits.inertia.raw() >> 16, 194_481 / 6);
    assert_eq!(
        mass_properties(
            &square_of(units(21).add(frac(1, 8))),
            LocalPose::default(),
            Fx::ONE
        ),
        Err(PhysicsError::LimitExceeded("mass properties"))
    );
    assert!(matches!(
        mass_properties(
            &ConvexShape::Circle { radius: Fx::ONE },
            LocalPose::default(),
            Fx::ONE
        ),
        Err(PhysicsError::InvalidValue(_))
    ));
}
