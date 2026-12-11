//! Test 21: the character controller against edges and chains, with no CCD body in the scene. A
//! character lands on a chain seam with the face normal, walks from flat ground up a chained
//! slope, steps onto a low closed chain, passes a one-sided platform from below (even with its
//! skin across the line), lands on it from above, and drops through it when `drop_through` names
//! the chain.

use physics::*;
use std::sync::Arc;

const SKIN: i32 = 128;

fn units(v: i32) -> Fx {
    Fx::from_int(v)
}

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(units(x), units(y))
}

fn half() -> Fx {
    Fx::ONE.div(units(2))
}

fn chain(points: Vec<Vec2Fx>, closed: bool) -> ColliderShape {
    ColliderShape::Chain(ChainShape {
        points: Arc::from(points),
        closed,
        ghost: [None, None],
        sided: Sidedness::One,
        first_segment: 0,
    })
}

/// One request for a circle of radius 1/2 starting at `start` against `shapes` (colliders 1, 2,
/// ... on a static body).
fn walk(
    shapes: Vec<ColliderShape>,
    start: Vec2Fx,
    delta: Vec2Fx,
    drop_through: Option<ColliderId>,
) -> CharacterResult {
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..PhysicsConfig::default()
    };
    let body = |id: u64, kind: BodyKind, at: Vec2Fx| {
        PhysicsCommand::InsertBody(
            BodyId(id),
            BodyDef {
                kind,
                pose: Pose {
                    position: WorldPos::from_units(at.x, at.y),
                    rotation: Angle(0),
                },
                velocity: Velocity::default(),
            },
        )
    };
    let collider = |id: u64, owner: u64, shape: ColliderShape| {
        PhysicsCommand::InsertCollider(
            ColliderId(id),
            ColliderDef {
                body: BodyId(owner),
                local_pose: LocalPose::default(),
                shape,
                filter: CollisionFilter::ALL,
                material: Material::default(),
                kind: ColliderKind::Solid,
            },
        )
    };
    let mut setup = vec![
        body(1, BodyKind::Static, v(0, 0)),
        body(2, BodyKind::Kinematic, start),
    ];
    let count = shapes.len() as u64;
    for (id, shape) in (1..).zip(shapes) {
        setup.push(collider(id, 1, shape));
    }
    setup.push(collider(
        count + 1,
        2,
        ColliderShape::Convex(ConvexShape::Circle { radius: half() }),
    ));
    let state = CommandState::default()
        .stage(&config, &setup)
        .expect("valid setup")
        .state;
    let request = CharacterMove {
        collider: ColliderId(count + 1),
        delta,
        skin: Fx(SKIN),
        min_ground_dot: Fx(46_341),
        max_step_height: half(),
        min_step_depth: Fx::ONE.div(units(4)),
        snap_down: Fx::ONE.div(units(8)),
        drop_through,
    };
    move_character(&config, &state, &request).expect("character moves")
}

fn ground(id: u64, normal: Vec2Fx) -> Option<GroundHit> {
    Some(GroundHit {
        collider: ColliderId(id),
        normal,
    })
}

#[test]
fn character_walks_chains_and_drops_through() {
    let up = v(0, 1);
    // A flat one-sided floor of unit segments facing up.
    let floor = || chain((-20..=20).rev().map(|x| v(x, 0)).collect(), false);
    // Half a unit above resting height, moving 2 right and 1 down: it meets the seam at x = 1
    // halfway, sees only the face normal, and slides the rest of the way along the floor.
    let resting = half().add(Fx(SKIN));
    let result = walk(
        vec![floor()],
        Vec2Fx::new(Fx::ZERO, resting.add(half())),
        Vec2Fx::new(units(2), units(-1)),
        None,
    );
    assert_eq!(result.moved, Vec2Fx::new(units(2), half().neg()));
    assert_eq!(result.ground, ground(1, up));
    // Walking along the seams changes nothing.
    let result = walk(
        vec![floor()],
        Vec2Fx::new(Fx::ZERO, resting),
        v(10, 0),
        None,
    );
    assert_eq!(result.moved, v(10, 0));
    assert_eq!(result.ground, ground(1, up));

    // Flat ground for x <= 0, then a chained slope of rise 1 over run 2 facing up and left.
    let slope = chain(
        (0..=6)
            .rev()
            .map(|k| v(2 * k, k))
            .chain([v(-4, 0)])
            .collect(),
        false,
    );
    let normal = Vec2Fx::new(Fx(-29_309), Fx(58_618));
    let result = walk(vec![slope], Vec2Fx::new(units(-2), resting), v(4, 0), None);
    assert!(result.moved.x > units(2), "{:?}", result.moved);
    assert!(result.moved.y > Fx::ZERO, "{:?}", result.moved);
    assert_eq!(result.ground, ground(1, normal));

    // A step a quarter unit high (a closed one-sided chain wound counterclockwise, so every face
    // points out) beside a floor ending at its foot.
    let step = chain(
        vec![
            v(2, 0),
            v(6, 0),
            Vec2Fx::new(units(6), Fx::ONE.div(units(4))),
            Vec2Fx::new(units(2), Fx::ONE.div(units(4))),
        ],
        true,
    );
    let short_floor = chain(vec![v(2, 0), v(-4, 0)], false);
    let result = walk(
        vec![short_floor, step],
        Vec2Fx::new(Fx::ZERO, resting),
        v(4, 0),
        None,
    );
    assert_eq!(result.ground, ground(2, up), "{result:?}");
    let lift = result.moved.y.sub(Fx::ONE.div(units(4))).abs();
    assert!(lift < Fx::ONE.div(units(64)), "{:?}", result.moved);
    assert!(result.moved.x > units(2), "{:?}", result.moved);

    // A one-sided platform along y = 3 facing up.
    let platform = || chain(vec![v(4, 3), v(-4, 3)], false);
    // From below it is not there, even when the skin already crosses its line.
    let below = walk(vec![platform()], v(0, 1), v(0, 4), None);
    assert_eq!(below.moved, v(0, 4));
    assert_eq!(below.ground, None);
    let touching = units(3).sub(half()).sub(Fx(SKIN / 2));
    let below = walk(
        vec![platform()],
        Vec2Fx::new(Fx::ZERO, touching),
        v(0, 2),
        None,
    );
    assert_eq!(below.moved, v(0, 2));
    // From above it holds, half a unit plus the skin over its line.
    let above = walk(
        vec![platform()],
        Vec2Fx::new(Fx::ZERO, units(4).add(resting)),
        v(0, -2),
        None,
    );
    assert_eq!(above.moved, v(0, -1));
    assert_eq!(above.ground, ground(1, up));
    // `drop_through` naming the chain lets the character fall through it.
    let dropped = walk(
        vec![platform()],
        Vec2Fx::new(Fx::ZERO, units(4).add(resting)),
        v(0, -2),
        Some(ColliderId(1)),
    );
    assert_eq!(dropped.moved, v(0, -2));
    assert_eq!(dropped.ground, None);
}
