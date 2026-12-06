//! Warm starting keeps a loaded chain together and lets an offset stack settle.

use physics::*;
use std::sync::Arc;

const LINKS: u64 = 10;
const STACK: u64 = 5;
const JOINT_GAP: i64 = 655;
const STACK_TICKS: u64 = 400;

fn world() -> PhysicsWorld {
    PhysicsWorld::new(
        Arc::new(FixedFactory::default()),
        fixed_backend_id(),
        PhysicsConfig::default(),
    )
    .unwrap()
}

fn pose(x: i32, y: i32) -> Pose {
    Pose {
        position: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
        ..Pose::default()
    }
}

fn body(id: u64, kind: BodyKind, at: Pose) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind,
            pose: at,
            velocity: Velocity::default(),
        },
    )
}

fn dynamic(mass: i32, inertia: i32, can_sleep: bool) -> BodyKind {
    BodyKind::Dynamic {
        mass: Fx::from_int(mass),
        inertia: Fx::from_int(inertia),
        ccd: false,
        can_sleep,
    }
}

fn circle(id: u64) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(id),
            local_pose: LocalPose::default(),
            shape: ColliderShape::Convex(ConvexShape::Circle {
                radius: Fx::ONE.div(Fx::from_int(2)),
            }),
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::Solid,
        },
    )
}

fn box_shape() -> ConvexShape {
    let half = Fx::ONE.div(Fx::from_int(2));
    ConvexShape::Box {
        half_extents: Vec2Fx::new(half, half),
    }
}

fn heavy_chain() -> Vec<PhysicsCommand> {
    let mut commands = vec![body(1, BodyKind::Static, pose(0, 0))];
    for link in 1..=LINKS {
        let (mass, inertia) = if link == LINKS { (8, 8) } else { (1, 1) };
        let id = link + 1;
        commands.push(body(
            id,
            dynamic(mass, inertia, true),
            pose(0, -(link as i32)),
        ));
        commands.push(circle(id));
        commands.push(PhysicsCommand::InsertJoint(
            JointId(link),
            JointDef {
                bodies: [BodyId(link), BodyId(id)],
                anchors: [Vec2Fx::ZERO, Vec2Fx::new(Fx::ZERO, Fx::ONE)],
                collide_connected: false,
                kind: JointKind::Revolute,
            },
        ));
    }
    commands
}

fn offset_stack() -> Vec<PhysicsCommand> {
    let half = Fx::ONE.div(Fx::from_int(2));
    let friction = Fx::from_int(4);
    let material = Material {
        friction,
        ..Material::default()
    };
    let mut commands = vec![
        body(1, BodyKind::Static, pose(0, -1)),
        PhysicsCommand::InsertCollider(
            ColliderId(1),
            ColliderDef {
                body: BodyId(1),
                local_pose: LocalPose::default(),
                shape: ColliderShape::Convex(ConvexShape::Aabb {
                    half_extents: Vec2Fx::new(Fx::from_int(20), half),
                }),
                filter: CollisionFilter::ALL,
                material,
                kind: ColliderKind::Solid,
            },
        ),
    ];
    for index in 0..STACK {
        let id = index + 2;
        let x = if index % 2 == 0 { 0 } else { 1 };
        commands.push(body(id, dynamic(1, 1, true), pose(x, index as i32)));
        commands.push(PhysicsCommand::InsertCollider(
            ColliderId(id),
            ColliderDef {
                body: BodyId(id),
                local_pose: LocalPose::default(),
                shape: ColliderShape::Convex(box_shape()),
                filter: CollisionFilter::ALL,
                material,
                kind: ColliderKind::Solid,
            },
        ));
    }
    commands
}

fn anchor_gap(world: &PhysicsWorld, body: u64) -> i64 {
    let config = PhysicsConfig::default();
    let first = world.body(BodyId(body)).unwrap();
    let [x, y] = config.relative_raw(first.pose.position).unwrap();
    let second = world.body(BodyId(body + 1)).unwrap();
    let [next_x, next_y] = config.relative_raw(second.pose.position).unwrap();
    let (sin, cos) = sin_cos(second.pose.rotation);
    let offset = rotate(Vec2Fx::new(Fx::ZERO, Fx::ONE), sin, cos);
    let dx = x - (next_x + i64::from(offset.x.raw()));
    let dy = y - (next_y + i64::from(offset.y.raw()));
    let length = Vec2Fx::new(Fx(dx as i32), Fx(dy as i32)).length_raw();
    i64::from(length)
}

#[test]
fn a_ten_link_chain_with_a_heavy_load_settles_and_keeps_its_anchors() {
    let mut world = world();
    world.step(&heavy_chain()).unwrap();
    let mut slept = false;
    for _ in 0..600 {
        world.step(&[]).unwrap();
        if (2..=LINKS + 1).all(|id| world.body(BodyId(id)).unwrap().sleeping) {
            slept = true;
            break;
        }
    }
    assert!(slept, "the loaded chain never slept");
    for link in 1..LINKS {
        assert!(
            anchor_gap(&world, link) <= JOINT_GAP,
            "link {link} left its joint"
        );
    }
}

#[test]
fn an_offset_stack_sleeps_within_the_warm_start_bound() {
    let mut world = world();
    world.step(&offset_stack()).unwrap();
    let mut slept_at = None;
    for tick in 1..=STACK_TICKS {
        world.step(&[]).unwrap();
        if (2..=STACK + 1).all(|id| world.body(BodyId(id)).unwrap().sleeping) {
            slept_at = Some(tick);
            break;
        }
    }
    assert!(
        slept_at.is_some(),
        "the offset stack did not sleep within {STACK_TICKS} ticks"
    );
}
