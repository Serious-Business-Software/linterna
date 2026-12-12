//! Test 26 (shapes and maps contract, fixed rule 8 and SA-11): `fracture` puts each piece's body
//! origin at its rounded centroid with its vertices relative to it, gives it the parent's point
//! velocity, keeps every material point on course through a free tick, splits the mass by area
//! and computes inertia about each centroid; `mass_properties` overflows `Fx` inertia just past a
//! 21-unit square.

use geom::{mul_round_div, round_div};
use physics::split::{
    FractureIds, MassProperties, SplitLine, fracture, mass_properties, split_convex,
};
use physics::*;
use std::sync::Arc;

fn units(v: i32) -> Fx {
    Fx::from_int(v)
}

fn frac(n: i32, d: i32) -> Fx {
    units(n).div(units(d))
}

fn v(x: Fx, y: Fx) -> Vec2Fx {
    Vec2Fx::new(x, y)
}

const TAU: i128 = 411_775;
/// Pieces of one plank never touch each other, so the free tick has no contacts.
const ALONE: CollisionFilter = CollisionFilter {
    layers: 1,
    mask: !1,
};
const ONE: i128 = 1 << 16;

fn world() -> PhysicsWorld {
    let factory = FixedFactory::default();
    let id = factory.id().clone();
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..PhysicsConfig::default()
    };
    PhysicsWorld::new(Arc::new(factory), id, config).unwrap()
}

struct Plank {
    shape: ConvexShape,
    local: LocalPose,
    pose: Pose,
    velocity: Velocity,
}

fn place(plank: &Plank) -> PhysicsWorld {
    let mut world = world();
    let body = BodyDef {
        kind: BodyKind::Dynamic {
            mass: units(2),
            inertia: units(3),
            ccd: false,
            can_sleep: false,
        },
        pose: plank.pose,
        velocity: plank.velocity,
    };
    let collider = ColliderDef {
        body: BodyId(1),
        local_pose: plank.local,
        shape: ColliderShape::Convex(plank.shape.clone()),
        filter: ALONE,
        material: Material::default(),
        kind: ColliderKind::Solid,
    };
    world
        .step(&[
            PhysicsCommand::InsertBody(BodyId(1), body),
            PhysicsCommand::InsertCollider(ColliderId(1), collider),
        ])
        .unwrap();
    world
}

const IDS: FractureIds = FractureIds {
    bodies: [BodyId(2), BodyId(3)],
    colliders: [ColliderId(2), ColliderId(3)],
};

fn wide(p: Vec2Fx) -> [i128; 2] {
    [i128::from(p.x.raw()), i128::from(p.y.raw())]
}

fn moments(ring: &[Vec2Fx]) -> (i128, i128, i128) {
    let n = ring.len();
    (0..n).fold((0, 0, 0), |(a, sx, sy), i| {
        let ([ax, ay], [bx, by]) = (wide(ring[i]), wide(ring[(i + 1) % n]));
        let cross = ax * by - ay * bx;
        (a + cross, sx + (ax + bx) * cross, sy + (ay + by) * cross)
    })
}

fn polygon(def: &ColliderDef) -> Vec<Vec2Fx> {
    match &def.shape {
        ColliderShape::Convex(ConvexShape::Polygon { vertices }) => vertices.clone(),
        other => panic!("not a polygon: {other:?}"),
    }
}

/// The rule 8 expectation for one split piece: body-frame vertices (one rounding per coordinate),
/// the rounded centroid, and the vertices relative to it after convexity repair.
fn expected_piece(piece: &ConvexShape, local: LocalPose) -> (Vec2Fx, Vec<Vec2Fx>) {
    let ConvexShape::Polygon { vertices } = piece else {
        unreachable!()
    };
    let (sin, cos) = sin_cos(local.rotation);
    let (s, c) = (i128::from(sin.raw()), i128::from(cos.raw()));
    let body: Vec<Vec2Fx> = vertices
        .iter()
        .map(|&p| {
            let [x, y] = wide(p);
            let turned = Vec2Fx::new(
                Fx(round_div(c * x - s * y, ONE).unwrap() as i32),
                Fx(round_div(s * x + c * y, ONE).unwrap() as i32),
            );
            local.offset.add(turned)
        })
        .collect();
    let (area2, sx, sy) = moments(&body);
    let centre = Vec2Fx::new(
        Fx(round_div(sx, 3 * area2).unwrap() as i32),
        Fx(round_div(sy, 3 * area2).unwrap() as i32),
    );
    let relative = body.iter().map(|&p| p.sub(centre)).collect();
    (centre, geom::raw::repair_convex(relative).unwrap())
}

fn strictly_convex(ring: &[Vec2Fx]) -> bool {
    let n = ring.len();
    (0..n).all(|i| geom::raw::orient(ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]) > 0)
}

#[test]
fn fracture_keeps_frame_mass_and_velocity() {
    // A turned, moving, spinning plank whose collider sits off its origin, turned again.
    let plank = Plank {
        shape: ConvexShape::Box {
            half_extents: v(units(2), frac(1, 4)),
        },
        local: LocalPose {
            offset: v(frac(1, 8), frac(-1, 16)),
            rotation: Angle(0x0800_0000),
        },
        pose: Pose {
            position: WorldPos::from_units(units(3), units(5)),
            rotation: Angle(0x1000_0000),
        },
        velocity: Velocity {
            linear: v(units(1), frac(-1, 2)),
            angular: frac(1, 4),
        },
    };
    let line = SplitLine {
        point: v(frac(1, 2), Fx::ZERO),
        direction: v(units(1), units(3)),
    };
    let mut broken = place(&plank);
    let mut whole = place(&plank);
    let parent = broken.body(BodyId(1)).unwrap();
    let commands = fracture(&broken, ColliderId(1), line, 0, IDS)
        .unwrap()
        .unwrap();
    assert_eq!(commands.len(), 5);
    assert_eq!(commands[0], PhysicsCommand::RemoveBody(BodyId(1)));
    let splits = split_convex(&plank.shape, line, 0).unwrap().unwrap();
    let (sin, cos) = sin_cos(parent.pose.rotation);
    let mut masses = Fx::ZERO;
    let mut pieces = Vec::new();
    for (i, split) in splits.iter().enumerate() {
        let (
            PhysicsCommand::InsertBody(body_id, body),
            PhysicsCommand::InsertCollider(collider_id, collider),
        ) = (&commands[1 + 2 * i], &commands[2 + 2 * i])
        else {
            panic!("piece {i}: {:?}", &commands[1 + 2 * i..3 + 2 * i]);
        };
        assert_eq!((*body_id, *collider_id), (IDS.bodies[i], IDS.colliders[i]));
        assert_eq!(collider.body, *body_id);
        assert_eq!(collider.local_pose, LocalPose::default());
        assert_eq!(
            (collider.filter, collider.material, collider.kind),
            (ALONE, Material::default(), ColliderKind::Solid)
        );
        // The origin is the rounded centroid of the body-frame piece, vertices relative to it.
        let (centre, relative) = expected_piece(split, plank.local);
        let vertices = polygon(collider);
        assert_eq!(vertices, relative, "piece {i}");
        assert!(strictly_convex(&vertices), "piece {i}: {vertices:?}");
        let (area2, sx, sy) = moments(&vertices);
        assert!(
            sx.abs() <= 3 * area2 && sy.abs() <= 3 * area2,
            "piece {i} centroid is off its origin"
        );
        let lever = rotate(centre, sin, cos);
        assert_eq!(body.pose.position, parent.pose.position + lever);
        assert_eq!(body.pose.rotation, parent.pose.rotation);
        // Point velocity: v + tau w x (R c) within one raw unit, the angular velocity unchanged.
        let w = i128::from(parent.velocity.angular.raw());
        let push = |r: Fx| round_div(TAU * w * i128::from(r.raw()), ONE * ONE).unwrap();
        let expected = [
            i128::from(parent.velocity.linear.x.raw()) + push(lever.y.neg()),
            i128::from(parent.velocity.linear.y.raw()) + push(lever.x),
        ];
        let got = wide(body.velocity.linear);
        assert!(
            (got[0] - expected[0]).abs() <= 1 && (got[1] - expected[1]).abs() <= 1,
            "piece {i}"
        );
        assert_eq!(body.velocity.angular, parent.velocity.angular);
        let BodyKind::Dynamic { mass, inertia, .. } = body.kind else {
            panic!("piece {i} is not dynamic");
        };
        // Inertia about the centroid: mass times the second moment over the area.
        let properties = mass_properties(
            &ConvexShape::Polygon {
                vertices: vertices.clone(),
            },
            LocalPose::default(),
            Fx::ONE,
        )
        .unwrap();
        let expected_inertia = mul_round_div(
            i128::from(mass.raw()),
            i128::from(properties.inertia.raw()),
            i128::from(properties.mass.raw()),
        )
        .unwrap();
        assert!(
            (i128::from(inertia.raw()) - expected_inertia).abs() <= 1,
            "piece {i}: {inertia:?}"
        );
        masses = masses.add(mass);
        pieces.push((*body_id, vertices, centre));
    }
    assert!(
        (masses.raw() - units(2).raw()).abs() <= 2,
        "masses sum to {masses:?}"
    );

    // One free tick (the insert batch's own): from its inserted pose each piece moves by exactly
    // v' dt and turns as the unbroken plank does in its next tick, and every material point lands
    // near where the unbroken plank's would.
    let before: Vec<BodyDef> = commands
        .iter()
        .filter_map(|command| match command {
            PhysicsCommand::InsertBody(_, body) => Some(*body),
            _ => None,
        })
        .collect();
    broken.step(&commands).unwrap();
    whole.step(&[]).unwrap();
    let plank_after = whole.body(BodyId(1)).unwrap();
    let dt = Fx::ONE.div(units(60));
    let spin = i128::from(parent.velocity.angular.raw()) * TAU / (60 * ONE); // phi in Q16.16 radians
    for ((id, vertices, centre), start) in pieces.iter().zip(&before) {
        let after = broken.body(*id).unwrap();
        assert_eq!(
            after.pose.position,
            start.pose.position + start.velocity.linear.scale(dt)
        );
        assert_eq!(after.pose.rotation, plank_after.pose.rotation);
        let (sin, cos) = sin_cos(after.pose.rotation);
        let reach = i128::from(centre.length_raw());
        let bound = reach * spin * spin / (2 * ONE * ONE) + 4 + 4 * reach / ONE;
        for &p in vertices {
            let piece_point = after.pose.position + rotate(p, sin, cos);
            let plank_point = plank_after.pose.position + rotate(centre.add(p), sin, cos);
            let gap = i128::from(piece_point.delta_to(plank_point).length_raw());
            assert!(gap <= bound, "{id:?} vertex {p:?}: {gap} raw > {bound}");
        }
    }

    // A box split down the middle: each half has half the mass and a rectangle's inertia.
    let square = Plank {
        shape: ConvexShape::Box {
            half_extents: v(units(1), frac(1, 2)),
        },
        local: LocalPose::default(),
        pose: Pose::default(),
        velocity: Velocity::default(),
    };
    let world_square = place(&square);
    let middle = SplitLine {
        point: Vec2Fx::ZERO,
        direction: v(Fx::ZERO, units(1)),
    };
    let halves = fracture(&world_square, ColliderId(1), middle, 0, IDS)
        .unwrap()
        .unwrap();
    for command in &halves[1..] {
        if let PhysicsCommand::InsertBody(_, body) = command {
            let BodyKind::Dynamic { mass, inertia, .. } = body.kind else {
                unreachable!()
            };
            assert_eq!(mass, units(1));
            // m (w^2 + h^2) / 12 with w = 1 and h = 1.
            assert!((inertia.raw() - 10_923).abs() <= 1, "{inertia:?}");
            assert_eq!(body.pose.position.local[1], Fx::ZERO);
        }
    }

    // Refusals: an AABB, a static body, and a piece past `max_shape_extent` from its centroid.
    let aabb = Plank {
        shape: ConvexShape::Aabb {
            half_extents: v(units(1), units(1)),
        },
        ..square
    };
    let line_up = SplitLine {
        point: Vec2Fx::ZERO,
        direction: v(Fx::ZERO, units(1)),
    };
    assert!(matches!(
        fracture(&place(&aabb), ColliderId(1), line_up, 0, IDS),
        Err(PhysicsError::InvalidValue(_))
    ));
    let long = Plank {
        shape: ConvexShape::Box {
            half_extents: v(units(128), frac(1, 2)),
        },
        ..aabb
    };
    let diagonal = SplitLine {
        point: Vec2Fx::ZERO,
        direction: v(units(256), units(1)),
    };
    assert!(split_convex(&long.shape, diagonal, 0).unwrap().is_some());
    assert_eq!(
        fracture(&place(&long), ColliderId(1), diagonal, 0, IDS),
        Ok(None)
    );
    assert_eq!(
        fracture(&world_square, ColliderId(9), middle, 0, IDS),
        Err(PhysicsError::MissingCollider(ColliderId(9)))
    );

    // mass_properties: a box off its origin, then the inertia limit near a 21-unit square.
    let props = mass_properties(
        &ConvexShape::Box {
            half_extents: v(units(2), units(1)),
        },
        LocalPose {
            offset: v(units(1), frac(1, 2)),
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
        (8 << 32, units(4), v(units(1), frac(1, 2)))
    );
    // 4 (4^2 + 2^2) / 12 = 80 / 12 units, 436,906.67 raw.
    assert!((inertia.raw() - 436_907).abs() <= 1, "{inertia:?}");
    let square_of = |side: Fx| ConvexShape::Box {
        half_extents: v(side.div(units(2)), side.div(units(2))),
    };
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
