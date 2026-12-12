//! Test 17 of the shapes and maps contract: on the fixed backend a box rests on and slides along
//! two-sided edges and chains, and removing an edge or chain under a sleeping box wakes it
//! (fixed rule 14).

use physics::*;
use std::sync::Arc;

fn units(v: i32) -> Fx {
    Fx::from_int(v)
}

fn at(x: Fx, y: Fx) -> Pose {
    Pose {
        position: WorldPos::from_units(x, y),
        ..Pose::default()
    }
}

fn backend() -> Box<dyn PhysicsBackend> {
    let factory = FixedFactory::default();
    let id = factory.id().clone();
    let mut registry = Registry::default();
    registry.register(id.clone(), &factory).unwrap();
    registry.create(&id, &PhysicsConfig::default()).unwrap()
}

fn collider(owner: BodyId, shape: ColliderShape) -> ColliderDef {
    ColliderDef {
        body: owner,
        local_pose: LocalPose::default(),
        shape,
        filter: CollisionFilter::ALL,
        material: Material {
            friction: Fx::ONE.div(units(4)),
            restitution: Fx::ZERO,
        },
        kind: ColliderKind::Solid,
    }
}

fn edge() -> ColliderShape {
    ColliderShape::Edge(EdgeShape {
        a: Vec2Fx::new(units(-8), Fx::ZERO),
        b: Vec2Fx::new(units(8), Fx::ZERO),
        ghost: [None, None],
        sided: Sidedness::Two,
    })
}

/// Eight two-unit segments along y = 0, from x = -8 to x = 8.
fn chain() -> ColliderShape {
    let points: Vec<Vec2Fx> = (-4..=4)
        .map(|i| Vec2Fx::new(units(2 * i), Fx::ZERO))
        .collect();
    ColliderShape::Chain(ChainShape {
        points: Arc::from(points),
        closed: false,
        ghost: [None, None],
        sided: Sidedness::Two,
        first_segment: 0,
    })
}

const BOX: BodyId = BodyId(1);
const FLOOR: BodyId = BodyId(2);
const LINE: ColliderId = ColliderId(2);

/// A unit box dropped from `height` onto `floor` on a static body at the origin.
fn scene(floor: ColliderShape, x: Fx, height: Fx) -> Box<dyn PhysicsBackend> {
    let mut world = backend();
    world
        .step(&[
            PhysicsCommand::InsertBody(
                BOX,
                BodyDef {
                    kind: BodyKind::Dynamic {
                        mass: Fx::ONE,
                        inertia: Fx::ONE,
                        ccd: false,
                        can_sleep: true,
                    },
                    pose: at(x, height),
                    velocity: Velocity::default(),
                },
            ),
            PhysicsCommand::InsertCollider(
                ColliderId(1),
                collider(
                    BOX,
                    ColliderShape::Convex(ConvexShape::Box {
                        half_extents: Vec2Fx::new(Fx::ONE.div(units(2)), Fx::ONE.div(units(2))),
                    }),
                ),
            ),
            PhysicsCommand::InsertBody(
                FLOOR,
                BodyDef {
                    kind: BodyKind::Static,
                    pose: Pose::default(),
                    velocity: Velocity::default(),
                },
            ),
            PhysicsCommand::InsertCollider(LINE, collider(FLOOR, floor)),
        ])
        .expect("the fixed backend accepts two-sided edges and chains");
    world
}

/// A position's offset from the origin.
trait Units {
    fn x(self) -> Fx;
    fn y(self) -> Fx;
}

impl Units for WorldPos {
    fn x(self) -> Fx {
        WorldPos::from_units(Fx::ZERO, Fx::ZERO).delta_to(self).x
    }

    fn y(self) -> Fx {
        WorldPos::from_units(Fx::ZERO, Fx::ZERO).delta_to(self).y
    }
}

fn height(world: &dyn PhysicsBackend) -> Fx {
    world.body(BOX).unwrap().pose.position.y()
}

/// Whether the box's angle is within about a degree of level.
fn level(world: &dyn PhysicsBackend) -> bool {
    let turn = world.body(BOX).unwrap().pose.rotation.0 as i32;
    turn.unsigned_abs() < u32::MAX / 360
}

fn resting(height: Fx) -> bool {
    // Resting on y = 0 puts the centre half a unit up, within a small penetration slop; two-sided
    // seams have no smoothing, so crossing one may lift the box by a few raw units.
    let half = Fx::ONE.div(units(2));
    height <= half.add(Fx::ONE.div(units(64))) && height >= half.sub(Fx::ONE.div(units(32)))
}

#[test]
fn two_sided_edges_hold_resting_bodies() {
    for floor in [edge(), chain()] {
        // Dropped from two units, the box comes to rest level on the line and sleeps.
        let mut world = scene(floor.clone(), Fx::ONE.div(units(3)), units(2));
        for _ in 0..400 {
            world.step(&[]).unwrap();
        }
        assert!(resting(height(world.as_ref())), "{floor:?}");
        assert!(level(world.as_ref()));
        assert!(
            world.body(BOX).unwrap().sleeping,
            "never slept on {floor:?}"
        );

        // Removing the line under the sleeping box wakes it, and it falls.
        world.step(&[PhysicsCommand::RemoveCollider(LINE)]).unwrap();
        assert!(
            !world.body(BOX).unwrap().sleeping,
            "{floor:?} left the box asleep"
        );
        for _ in 0..30 {
            world.step(&[]).unwrap();
        }
        assert!(height(world.as_ref()) < Fx::ZERO, "the box did not fall");

        // A box pushed along the line slides across it (and across the chain's seams) without
        // leaving it, tipping or stopping dead, and friction slows it.
        let mut world = scene(floor.clone(), units(-6), Fx::ONE.div(units(2)));
        for _ in 0..30 {
            world.step(&[]).unwrap();
        }
        let start = world.body(BOX).unwrap().pose.position.x();
        world
            .step(&[PhysicsCommand::SetVelocity(
                BOX,
                Velocity {
                    linear: Vec2Fx::new(units(6), Fx::ZERO),
                    angular: Fx::ZERO,
                },
            )])
            .unwrap();
        let mut last = start;
        for tick in 0..60 {
            world.step(&[]).unwrap();
            let body = world.body(BOX).unwrap();
            let x = body.pose.position.x();
            assert!(resting(height(world.as_ref())), "{floor:?} tick {tick}");
            assert!(level(world.as_ref()), "{floor:?} tick {tick}");
            assert!(x >= last, "{floor:?} slid back at tick {tick}");
            last = x;
        }
        assert!(last.sub(start) > units(3), "{floor:?} slid only {last:?}");
        let speed = world.body(BOX).unwrap().velocity.linear.x;
        assert!(speed < units(6), "friction never slowed the box");
    }
}
