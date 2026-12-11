//! The convex kernels moved from `physics` to `geom` (SM0-3) with identical behavior: both paths
//! name the same items and give the same results, and the new constructors validate.

use fixed::{Fx, Vec2Fx};
use geom::raw::{closest_features, contact_manifold, cores_meet, dot_raw, length, radii, unit};
use geom::{CAST_STEP_BUDGET, Convex, GeomError, Segment, Sidedness};
use physics::{Angle, ConvexShape, LocalPose, place_shape};

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx(x), Fx(y))
}

fn placed() -> Vec<Convex> {
    let shapes = [
        ConvexShape::Circle { radius: Fx(40_000) },
        ConvexShape::Aabb {
            half_extents: v(70_000, 30_000),
        },
        ConvexShape::Box {
            half_extents: v(50_000, 90_000),
        },
        ConvexShape::Polygon {
            vertices: vec![v(-60_000, -40_000), v(70_000, -50_000), v(10_000, 80_000)],
        },
        ConvexShape::Capsule {
            half_segment: Fx(60_000),
            radius: Fx(20_000),
        },
    ];
    let mut out = Vec::new();
    for (i, shape) in shapes.iter().enumerate() {
        let at = v(30_000 * i as i32, -20_000 * i as i32);
        let turn = Angle(0x1234_5678u32.wrapping_mul(i as u32 + 1));
        out.push(place_shape(shape, at, turn, LocalPose::default()));
    }
    out
}

#[test]
fn geom_kernels_match_physics_paths() {
    assert_eq!(geom::CAST_STEP_BUDGET, physics::CAST_STEP_BUDGET);
    assert_eq!(CAST_STEP_BUDGET, 64);
    let shapes = placed();
    let mut hits = 0;
    for a in &shapes {
        for b in &shapes {
            let ours: Option<geom::Contact> = geom::contact(a, b);
            let theirs: Option<physics::Contact> = physics::contact(a, b);
            assert_eq!(ours, theirs);
            hits += usize::from(ours.is_some());
            let delta = v(300_000, -120_000);
            let from = a.translate(v(-200_000, 80_000));
            let cast: Option<geom::CastHit> = geom::cast(&from, b, delta);
            assert_eq!(cast, physics::cast(&from, b, delta));
            // The raw helpers are reachable and agree with the public kernels.
            let manifold = contact_manifold(a, b);
            assert_eq!(manifold.is_some(), ours.is_some());
            if let (Some(m), Some(c)) = (manifold, ours) {
                assert_eq!(m.normal, c.normal);
                assert!(!m.points.is_empty());
            }
            let (p, q, distance_sq) = closest_features(a.core(), b.core());
            let root = u128::from(length(distance_sq));
            assert!(root * root <= distance_sq);
            let _ = (p, q, cores_meet(a.core(), b.core()), radii(a, b));
        }
    }
    assert!(hits > shapes.len(), "{hits}");
    assert_eq!(dot_raw(v(3, 4), v(5, -6)), 15 - 24);
    assert_eq!(unit(v(0, 5 << 16)), v(0, 1 << 16));
}

#[test]
fn from_parts_validates_cores() {
    let r = Fx(1 << 16);
    assert_eq!(Convex::from_parts(vec![], r), Err(GeomError::TooFewPoints));
    assert_eq!(
        Convex::from_parts(vec![v(0, 0)], Fx(-1)),
        Err(GeomError::OutOfRange)
    );
    assert!(Convex::from_parts(vec![v(5, 5)], r).is_ok());
    assert_eq!(
        Convex::from_parts(vec![v(5, 5), v(5, 5)], r),
        Err(GeomError::Degenerate)
    );
    assert!(Convex::from_parts(vec![v(0, 0), v(9, 0)], Fx::ZERO).is_ok());
    let square = vec![v(0, 0), v(10, 0), v(10, 10), v(0, 10)];
    let ok = Convex::from_parts(square.clone(), Fx::ZERO).unwrap();
    assert_eq!(ok.core(), &square[..]);
    assert_eq!(ok, Convex::from_parts_unchecked(square.clone(), Fx::ZERO));
    let clockwise: Vec<Vec2Fx> = square.iter().rev().copied().collect();
    assert_eq!(
        Convex::from_parts(clockwise, Fx::ZERO),
        Err(GeomError::NotConvex)
    );
    let flat = vec![v(0, 0), v(5, 0), v(10, 0), v(10, 10)];
    assert_eq!(
        Convex::from_parts(flat, Fx::ZERO),
        Err(GeomError::NotConvex)
    );
    let reflex = vec![v(0, 0), v(10, 0), v(4, 4), v(0, 10)];
    assert_eq!(
        Convex::from_parts(reflex, Fx::ZERO),
        Err(GeomError::NotConvex)
    );
    // A pentagram turns left at every vertex but winds twice.
    let star = vec![v(0, 10), v(-6, -8), v(10, 3), v(-10, 3), v(6, -8)];
    assert_eq!(
        Convex::from_parts(star, Fx::ZERO),
        Err(GeomError::NotConvex)
    );
    let far = vec![
        v(i32::MIN, i32::MIN),
        v(i32::MAX, i32::MIN),
        v(i32::MAX, i32::MAX),
    ];
    assert!(Convex::from_parts(far, Fx::ZERO).is_ok());
}

#[test]
fn probes_are_centred_on_the_origin() {
    let circle = Convex::circle(Fx(3 << 16));
    assert_eq!(circle.core(), &[v(0, 0)]);
    assert_eq!(circle.radius(), Fx(3 << 16));
    let aabb = Convex::aabb(v(2 << 16, 1 << 16));
    assert_eq!(
        aabb.core(),
        &[
            v(-2 << 16, -1 << 16),
            v(2 << 16, -1 << 16),
            v(2 << 16, 1 << 16),
            v(-2 << 16, 1 << 16)
        ]
    );
    assert_eq!(aabb.radius(), Fx::ZERO);
    assert_eq!(
        aabb,
        place_shape(
            &ConvexShape::Aabb {
                half_extents: v(2 << 16, 1 << 16)
            },
            v(0, 0),
            Angle(0x4000_0000),
            LocalPose::default()
        )
    );
    let segment = Segment {
        a: v(0, 0),
        b: v(1 << 16, 0),
        ghost: [None, Some(v(2 << 16, 0))],
        sided: Sidedness::One,
    };
    assert_ne!(segment.sided, Sidedness::Two);
}
