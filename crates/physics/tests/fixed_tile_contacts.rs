//! Dynamic convex bodies resting on solid tile maps in the fixed solver.

use physics::*;
use std::sync::Arc;

fn world() -> PhysicsWorld {
    PhysicsWorld::new(
        Arc::new(FixedFactory::default()),
        fixed_backend_id(),
        PhysicsConfig::default(),
    )
    .unwrap()
}

fn pose(x: Fx, y: Fx) -> Pose {
    Pose {
        position: WorldPos::from_units(x, y),
        ..Pose::default()
    }
}

fn dynamic(can_sleep: bool) -> BodyKind {
    BodyKind::Dynamic {
        mass: Fx::ONE,
        inertia: Fx::ONE,
        ccd: false,
        can_sleep,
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

fn convex(
    id: u64,
    owner: u64,
    shape: ConvexShape,
    friction: Fx,
    restitution: Fx,
    filter: CollisionFilter,
) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(owner),
            local_pose: LocalPose::default(),
            shape: ColliderShape::Convex(shape),
            filter,
            material: Material {
                friction,
                restitution,
            },
            kind: ColliderKind::Solid,
        },
    )
}

fn tiles(
    id: u64,
    owner: u64,
    bounds: TileRect,
    solid: Vec<TileCoord>,
    material: Material,
    filter: CollisionFilter,
    kind: ColliderKind,
) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(owner),
            local_pose: LocalPose::default(),
            shape: ColliderShape::TileMap { bounds, solid },
            filter,
            material,
            kind,
        },
    )
}

fn half() -> Fx {
    Fx::ONE.div(Fx::from_int(2))
}

fn floor() -> (TileRect, Vec<TileCoord>) {
    let bounds = TileRect {
        min: TileCoord { x: -2, y: -1 },
        size: [5, 1],
    };
    let solid = (-2..=2).map(|x| TileCoord { x, y: -1 }).collect::<Vec<_>>();
    (bounds, solid)
}

fn floor_commands(
    material: Material,
    filter: CollisionFilter,
    kind: ColliderKind,
) -> Vec<PhysicsCommand> {
    let (bounds, solid) = floor();
    vec![
        body(1, BodyKind::Static, pose(Fx::ZERO, Fx::ZERO)),
        tiles(1, 1, bounds, solid, material, filter, kind),
    ]
}

fn box_collider(friction: Fx, restitution: Fx, filter: CollisionFilter) -> PhysicsCommand {
    convex(
        2,
        2,
        ConvexShape::Box {
            half_extents: Vec2Fx::new(half(), half()),
        },
        friction,
        restitution,
        filter,
    )
}

fn circle_collider(radius: Fx, restitution: Fx) -> PhysicsCommand {
    convex(
        2,
        2,
        ConvexShape::Circle { radius },
        Fx::ZERO,
        restitution,
        CollisionFilter::ALL,
    )
}

fn relative(world: &PhysicsWorld, id: u64) -> (Fx, Fx, Angle) {
    let state = world.body(BodyId(id)).unwrap();
    let config = PhysicsConfig::default();
    let [x, y] = config.relative_raw(state.pose.position).unwrap();
    (Fx(x as i32), Fx(y as i32), state.pose.rotation)
}

#[test]
fn a_dynamic_box_dropped_on_a_tile_floor_rests_square_and_sleeps() {
    let mut commands = floor_commands(
        Material::default(),
        CollisionFilter::ALL,
        ColliderKind::Solid,
    );
    commands.push(body(2, dynamic(true), pose(half(), Fx::from_int(2))));
    commands.push(box_collider(
        Fx::ONE.div(Fx::from_int(4)),
        Fx::ZERO,
        CollisionFilter::ALL,
    ));
    let mut world = world();
    world.step(&commands).unwrap();
    for _ in 0..600 {
        world.step(&[]).unwrap();
    }
    let (_, y, rotation) = relative(&world, 2);
    let bottom = y.sub(half());
    assert!(
        bottom.raw().abs() <= 1_311,
        "box bottom is {} raw units from the floor top",
        bottom.raw()
    );
    assert_eq!(rotation, Angle(0));
    assert!(
        world.body(BodyId(2)).unwrap().sleeping,
        "the box never slept"
    );
}

#[test]
fn a_bouncy_circle_settles_on_the_tile_floor_after_rebounding() {
    let material = Material {
        friction: Fx::ZERO,
        restitution: Fx::ONE.div(Fx::from_int(2)).add(Fx(6_554)),
    };
    let mut commands = floor_commands(material, CollisionFilter::ALL, ColliderKind::Solid);
    commands.push(body(2, dynamic(true), pose(half(), Fx::from_int(3))));
    commands.push(circle_collider(half(), material.restitution));
    let mut world = world();
    world.step(&commands).unwrap();
    let mut fell = false;
    let mut bounced = false;
    for _ in 0..600 {
        world.step(&[]).unwrap();
        let velocity = world.body(BodyId(2)).unwrap().velocity.linear.y;
        if velocity < Fx::ZERO {
            fell = true;
        } else if fell && velocity > Fx::ZERO {
            bounced = true;
        }
    }
    let (_, y, _) = relative(&world, 2);
    let bottom = y.sub(half());
    assert!(bounced, "the circle never rebounded");
    assert!(
        bottom.raw().abs() <= 1_311,
        "circle bottom is {} raw units from the floor top",
        bottom.raw()
    );
}

#[test]
fn a_filtered_out_tile_floor_never_contacts_the_body() {
    let filter = CollisionFilter { layers: 1, mask: 1 };
    let tile_filter = CollisionFilter { layers: 2, mask: 2 };
    let mut commands = floor_commands(Material::default(), tile_filter, ColliderKind::Solid);
    commands.push(body(2, dynamic(true), pose(half(), Fx::from_int(2))));
    commands.push(box_collider(Fx::ZERO, Fx::ZERO, filter));
    let mut world = world();
    world.step(&commands).unwrap();
    for _ in 0..120 {
        world.step(&[]).unwrap();
    }
    let (_, y, _) = relative(&world, 2);
    assert!(y < Fx::ONE.neg(), "filtered body stopped at {y:?}");
}

#[test]
fn a_sensor_tile_map_never_produces_a_solid_contact() {
    let mut commands = floor_commands(
        Material::default(),
        CollisionFilter::ALL,
        ColliderKind::Sensor,
    );
    commands.push(body(2, dynamic(true), pose(half(), Fx::from_int(2))));
    commands.push(box_collider(Fx::ZERO, Fx::ZERO, CollisionFilter::ALL));
    let mut world = world();
    world.step(&commands).unwrap();
    for _ in 0..120 {
        world.step(&[]).unwrap();
    }
    let (_, y, _) = relative(&world, 2);
    assert!(y < Fx::ONE.neg(), "sensor floor stopped the body at {y:?}");
}

#[test]
fn removing_the_floor_tile_under_a_resting_box_makes_it_fall() {
    let mut commands = floor_commands(
        Material::default(),
        CollisionFilter::ALL,
        ColliderKind::Solid,
    );
    commands.push(body(2, dynamic(true), pose(half(), Fx::from_int(2))));
    commands.push(box_collider(
        Fx::ONE.div(Fx::from_int(4)),
        Fx::ZERO,
        CollisionFilter::ALL,
    ));
    let mut world = world();
    world.step(&commands).unwrap();
    for _ in 0..240 {
        world.step(&[]).unwrap();
    }
    assert!(
        world.body(BodyId(2)).unwrap().sleeping,
        "the box never slept"
    );
    world
        .step(&[PhysicsCommand::EditTiles(
            ColliderId(1),
            vec![TileEdit {
                at: TileCoord { x: 0, y: -1 },
                solid: false,
            }],
        )])
        .unwrap();
    for _ in 0..60 {
        world.step(&[]).unwrap();
    }
    let (_, y, _) = relative(&world, 2);
    assert!(y < Fx::ONE.neg(), "the box stayed at {y:?} after the edit");
}
