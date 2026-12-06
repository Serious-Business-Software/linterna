//! A ball already touching a tile wall and pushed by a touching neighbour must not be driven into the wall: the
//! motion clamp skipped hits at time zero (and hits that start inside the contact slop, which report no normal) and
//! left them to the contact solver, which cannot absorb a pile's push in one solve.

use physics::*;
use std::sync::Arc;

fn pose(x: Fx, y: Fx) -> Pose {
    Pose {
        position: WorldPos::from_units(x, y),
        ..Pose::default()
    }
}

fn ball(id: u64, x: Fx, speed: i32) -> [PhysicsCommand; 2] {
    [
        PhysicsCommand::InsertBody(
            BodyId(id),
            BodyDef {
                kind: BodyKind::Dynamic {
                    mass: Fx::ONE,
                    inertia: Fx::ONE,
                    ccd: false,
                    can_sleep: false,
                },
                pose: pose(x, Fx::ONE.div(Fx::from_int(2))),
                velocity: Velocity {
                    linear: Vec2Fx::new(Fx::from_int(speed), Fx::ZERO),
                    angular: Fx::ZERO,
                },
            },
        ),
        PhysicsCommand::InsertCollider(
            ColliderId(id),
            ColliderDef {
                body: BodyId(id),
                local_pose: LocalPose::default(),
                shape: ColliderShape::Convex(ConvexShape::Circle {
                    radius: Fx::ONE.div(Fx::from_int(4)),
                }),
                filter: CollisionFilter::ALL,
                material: Material::default(),
                kind: ColliderKind::Solid,
            },
        ),
    ]
}

fn pile_world() -> PhysicsWorld {
    let mut solid: Vec<TileCoord> = (-10..=10).map(|x| TileCoord { x, y: -1 }).collect();
    solid.extend((0..5).map(|y| TileCoord { x: 7, y }));
    solid.extend((0..5).map(|y| TileCoord { x: -10, y }));
    solid.sort();
    let mut world = PhysicsWorld::new(
        Arc::new(FixedFactory::default()),
        fixed_backend_id(),
        PhysicsConfig {
            gravity: Vec2Fx::new(Fx::ZERO, Fx::from_int(-10)),
            ..PhysicsConfig::default()
        },
    )
    .unwrap();
    world
        .step(&[
            PhysicsCommand::InsertBody(
                BodyId(1),
                BodyDef {
                    kind: BodyKind::Static,
                    pose: pose(Fx::ZERO, Fx::ZERO),
                    velocity: Velocity::default(),
                },
            ),
            PhysicsCommand::InsertCollider(
                ColliderId(1),
                ColliderDef {
                    body: BodyId(1),
                    local_pose: LocalPose::default(),
                    shape: ColliderShape::TileMap {
                        bounds: TileRect {
                            min: TileCoord { x: -10, y: -1 },
                            size: [21, 6],
                        },
                        solid,
                    },
                    filter: CollisionFilter::ALL,
                    material: Material {
                        friction: Fx(19_661),
                        restitution: Fx::ZERO,
                    },
                    kind: ColliderKind::Solid,
                },
            ),
        ])
        .unwrap();
    world
}

fn fired(id: u64, height: Fx, speed: i32) -> [PhysicsCommand; 2] {
    let [body, collider] = ball(id, Fx::from_int(-8), speed);
    let PhysicsCommand::InsertBody(body_id, mut def) = body else {
        unreachable!()
    };
    def.pose = pose(Fx::from_int(-8), height);
    let PhysicsCommand::InsertCollider(collider_id, mut shape) = collider else {
        unreachable!()
    };
    shape.material = Material {
        friction: Fx(19_661),
        restitution: Fx(19_661),
    };
    [
        PhysicsCommand::InsertBody(body_id, def),
        PhysicsCommand::InsertCollider(collider_id, shape),
    ]
}

fn x_of(world: &PhysicsWorld, id: u64) -> i64 {
    PhysicsConfig::default()
        .relative_raw(world.body(BodyId(id)).unwrap().pose.position)
        .unwrap()[0]
}

#[test]
fn balls_piling_against_a_tile_wall_do_not_push_the_first_one_into_it() {
    let one = i64::from(Fx::ONE.raw());
    let near_side = 7 * one - one / 4;
    let mut world = pile_world();
    for tick in 1..300u32 {
        let mut commands = Vec::new();
        let shot = tick / 40;
        if tick % 40 == 0 && (1..=5).contains(&shot) {
            let height = Fx::ONE.add(Fx(32_768).mul(Fx::from_int(shot as i32 - 1)));
            commands.extend(fired(1 + u64::from(shot), height, 20));
        }
        world.step(&commands).unwrap();
        for id in 2..=6 {
            if world.body(BodyId(id)).is_none() {
                continue;
            }
            let x = x_of(&world, id);
            // Balls in a pile overlap the wall slightly for a tick while position correction (20 percent per pass)
            // separates them; 1/8 of a unit allows that and still catches a ball driven into the wall.
            assert!(
                x <= near_side + one / 8,
                "tick {tick}: ball {id} is at {x}, {} past the wall's near side",
                x - near_side
            );
        }
    }
}
