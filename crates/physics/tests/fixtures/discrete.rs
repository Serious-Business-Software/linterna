use super::common::*;
use physics::scripted::Query;
use physics::*;

pub fn body_commands() -> Case {
    let mut first = Step::new(vec![
        body(1, dynamic(false), pose(0, 0)),
        PhysicsCommand::ApplyImpulse {
            body: BodyId(1),
            linear: v(1, 0),
            angular: Fx::ZERO,
        },
        body(2, BodyKind::Kinematic, pose(0, 4)),
        PhysicsCommand::SetKinematicTarget(BodyId(2), pose(1, 4)),
        body(3, BodyKind::Static, pose(5, 4)),
        attach(1, circle()),
        PhysicsCommand::InsertCollider(ColliderId(2), collider(1, circle())),
    ]);
    first.frame.bodies = vec![
        (BodyId(1), view(pose(1, 0), v(1, 0), false)),
        (BodyId(3), view(pose(5, 4), Vec2Fx::ZERO, false)),
    ];
    let mut second = Step::new(vec![PhysicsCommand::RemoveBody(BodyId(1))]);
    second.removed = vec![BodyId(1)];
    second.frame.bodies = vec![
        (BodyId(2), view(pose(1, 4), Vec2Fx::ZERO, false)),
        (BodyId(3), view(pose(5, 4), Vec2Fx::ZERO, false)),
    ];
    second.rejected = vec![vec![
        PhysicsCommand::RemoveBody(BodyId(3)),
        PhysicsCommand::SetFilter(ColliderId(17), CollisionFilter::ALL),
    ]];
    let mut last = Step::new(vec![]);
    last.rejected = vec![
        vec![body(1, dynamic(false), pose(0, 0))],
        vec![PhysicsCommand::RemoveCollider(ColliderId(1))],
        vec![PhysicsCommand::RemoveCollider(ColliderId(2))],
    ];
    let mut case = Case::new(vec![first, second, last]);
    case.config.tick_hz = 1;
    case
}

pub fn geometry() -> Case {
    let half = Fx(Fx::ONE.0 / 2);
    let shapes = [
        circle(),
        ConvexShape::Aabb {
            half_extents: Vec2Fx::new(Fx::ONE, half),
        },
        ConvexShape::Box {
            half_extents: Vec2Fx::new(Fx::ONE, half),
        },
        ConvexShape::Polygon {
            vertices: vec![v(-1, -1), v(1, -1), v(0, 1)],
        },
        ConvexShape::Capsule {
            half_segment: Fx::ONE,
            radius: half,
        },
    ];
    let mut step = Step::new(vec![]);
    for (i, shape) in shapes.into_iter().enumerate() {
        let id = i as u64 + 1;
        let x = 4 * i as i32 + 4;
        let mut body_pose = pose(x, 0);
        let mut def = collider(id, shape);
        let origin = match id {
            2 => {
                body_pose.rotation = Angle(1 << 30);
                def.local_pose.offset = v(1, 0);
                place(Fx::from_int(x + 1).add(half), Fx::ZERO)
            }
            3 => {
                body_pose.rotation = Angle(1 << 30);
                place(Fx::from_int(x), Fx(49_152))
            }
            5 => place(Fx::from_int(x), Fx(81_920)),
            _ => body_pose.position,
        };
        step.commands.push(body(id, BodyKind::Static, body_pose));
        step.commands
            .push(PhysicsCommand::InsertCollider(ColliderId(id), def));
        step.frame
            .queries
            .push((ray(origin, Vec2Fx::ZERO), Some(hit(id, Fx::ZERO, None))));
    }
    let below_seam = TileCoord { x: -1, y: -1 };
    let above_seam = TileCoord { x: -1, y: 0 };
    step.commands.push(body(6, BodyKind::Static, pose(0, 0)));
    step.commands.push(tile_map(
        6,
        below_seam,
        [1, 2],
        vec![below_seam, above_seam],
    ));
    for (y, tile) in [(half.neg(), below_seam), (half, above_seam)] {
        step.frame.queries.push((
            ray(place(Fx::ONE, y), v(-1, 0)),
            Some(Hit {
                tile: Some(tile),
                ..hit(6, Fx::ONE, Some(v(1, 0)))
            }),
        ));
    }
    step.frame.queries.extend([
        (
            ray(place(Fx::ONE, Fx::ZERO), v(-1, 0)),
            Some(Hit {
                tile: Some(below_seam),
                ..hit(6, Fx::ONE, Some(v(1, 0)))
            }),
        ),
        (
            Query::Shape {
                shape: circle(),
                start: Pose {
                    position: place(half, half.neg()),
                    ..Pose::default()
                },
                delta: v(0, 1),
                filter: filter(),
            },
            Some(Hit {
                tile: Some(below_seam),
                ..hit(6, Fx::ZERO, Some(v(1, 0)))
            }),
        ),
    ]);
    Case::new(vec![step])
}

pub fn sensors() -> Case {
    let a = CollisionFilter { layers: 1, mask: 2 };
    let b = CollisionFilter { layers: 2, mask: 1 };
    let sensor = |id| {
        PhysicsCommand::InsertCollider(
            ColliderId(id),
            ColliderDef {
                filter: a,
                kind: ColliderKind::Sensor,
                ..collider(id, circle())
            },
        )
    };
    let mut first = Step::new(vec![
        body(1, BodyKind::Static, pose(0, 0)),
        body(2, BodyKind::Kinematic, pose(0, 0)),
        body(3, dynamic(false), pose(0, 0)),
        sensor(1),
        sensor(2),
        PhysicsCommand::InsertCollider(
            ColliderId(3),
            ColliderDef {
                filter: b,
                ..collider(3, circle())
            },
        ),
    ]);
    first.frame.sensors = vec![
        event(1, 3, SensorEdge::Enter),
        event(2, 3, SensorEdge::Enter),
    ];
    let mut stable = Step::new(vec![]);
    stable.frame.bodies = vec![(BodyId(3), view(pose(0, 0), Vec2Fx::ZERO, false))];
    let mut exit = Step::new(vec![
        PhysicsCommand::SetFilter(ColliderId(2), CollisionFilter { layers: 1, mask: 0 }),
        PhysicsCommand::RemoveCollider(ColliderId(1)),
    ]);
    exit.frame.sensors = vec![event(1, 3, SensorEdge::Exit), event(2, 3, SensorEdge::Exit)];
    Case::new(vec![first, stable, exit, Step::new(vec![])])
}

pub fn casts() -> Case {
    let half = Fx(32_768);
    let mut step = Step::new(vec![
        body(1, BodyKind::Static, pose(1, 0)),
        body(2, BodyKind::Static, pose(1, 0)),
        attach(
            1,
            ConvexShape::Aabb {
                half_extents: Vec2Fx::new(half, half),
            },
        ),
        attach(
            2,
            ConvexShape::Aabb {
                half_extents: Vec2Fx::new(half, half),
            },
        ),
    ]);
    let boundary = place(half, Fx::ZERO);
    let normal = Some(v(-1, 0));
    step.frame.queries = vec![
        (
            ray(pose(0, 0).position, Vec2Fx::new(half, Fx::ZERO)),
            Some(hit(1, Fx::ONE, normal)),
        ),
        (
            ray(pose(1, 0).position, v(-1, 0)),
            Some(hit(1, Fx::ZERO, None)),
        ),
        (
            ray(pose(1, 0).position, Vec2Fx::ZERO),
            Some(hit(1, Fx::ZERO, None)),
        ),
        (ray(boundary, v(1, 0)), Some(hit(1, Fx::ZERO, normal))),
        (ray(boundary, v(0, 1)), Some(hit(1, Fx::ZERO, normal))),
        (ray(boundary, v(-1, 0)), None),
        (
            Query::Ray {
                start: pose(0, 0).position,
                delta: v(1, 0),
                filter: QueryFilter {
                    exclude_body: Some(BodyId(1)),
                    ..filter()
                },
            },
            Some(hit(2, half, normal)),
        ),
        (
            Query::Shape {
                shape: circle(),
                start: pose(-1, 0),
                delta: v(1, 0),
                filter: filter(),
            },
            Some(hit(1, Fx::ONE, normal)),
        ),
        (
            Query::Ray {
                start: pose(0, 0).position,
                delta: v(1, 0),
                filter: QueryFilter {
                    collision: CollisionFilter { layers: 1, mask: 0 },
                    ..filter()
                },
            },
            None,
        ),
    ];
    step.commands.extend([
        body(3, BodyKind::Static, pose(4, 0)),
        body(4, BodyKind::Static, pose(6, 0)),
        PhysicsCommand::InsertCollider(
            ColliderId(3),
            ColliderDef {
                kind: ColliderKind::Sensor,
                ..collider(3, circle())
            },
        ),
        PhysicsCommand::InsertCollider(
            ColliderId(4),
            ColliderDef {
                kind: ColliderKind::OneWay {
                    local_normal: v(0, 1),
                },
                ..collider(4, box_for_cast(half))
            },
        ),
    ]);
    for (id, x, inclusion) in [
        (
            3,
            4,
            QueryFilter {
                include_sensors: true,
                ..filter()
            },
        ),
        (
            4,
            6,
            QueryFilter {
                include_one_way: true,
                ..filter()
            },
        ),
    ] {
        let start = pose(x, 0).position;
        step.frame.queries.extend([
            (ray(start, Vec2Fx::ZERO), None),
            (
                Query::Ray {
                    start,
                    delta: Vec2Fx::ZERO,
                    filter: inclusion,
                },
                Some(hit(id, Fx::ZERO, None)),
            ),
        ]);
    }
    Case::new(vec![step])
}

fn box_for_cast(half: Fx) -> ConvexShape {
    ConvexShape::Box {
        half_extents: Vec2Fx::new(half, half),
    }
}

pub fn tile_edits() -> Case {
    let door = TileCoord { x: 1, y: 0 };
    let mut closed = Step::new(vec![
        body(1, BodyKind::Static, pose(0, 0)),
        tile_map(1, door, [1, 1], vec![door]),
    ]);
    let query = ray(place(Fx::ZERO, Fx(32_768)), v(1, 0));
    let expected = Hit {
        tile: Some(door),
        ..hit(1, Fx::ONE, Some(v(-1, 0)))
    };
    closed.frame.queries = vec![(query.clone(), Some(expected))];
    let mut open = Step::new(vec![PhysicsCommand::EditTiles(
        ColliderId(1),
        vec![TileEdit {
            at: door,
            solid: false,
        }],
    )]);
    open.frame.queries = vec![(query.clone(), None)];
    let mut reclosed = Step::new(vec![PhysicsCommand::EditTiles(
        ColliderId(1),
        vec![TileEdit {
            at: door,
            solid: true,
        }],
    )]);
    reclosed.frame.queries = vec![(query, Some(expected))];
    let mut case = Case::new(vec![closed, open, reclosed]);
    case.quality = verify_door_contact;
    case
}

fn verify_door_contact(registry: &Registry<'_>, id: &BackendId) {
    if !registry
        .find(id)
        .unwrap()
        .supports(Capability::TileContacts)
    {
        return;
    }
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..PhysicsConfig::default()
    };
    let door = TileCoord { x: 1, y: 0 };
    for solid in [false, true] {
        let mut world = registry.create(id, &config).unwrap();
        world
            .step(&[
                body(1, BodyKind::Static, pose(0, 0)),
                tile_map(1, door, [1, 1], vec![door]),
                body(
                    2,
                    dynamic(true),
                    Pose {
                        position: place(Fx::ZERO, Fx(32_768)),
                        ..Pose::default()
                    },
                ),
                attach(2, circle()),
            ])
            .unwrap();
        world
            .step(&[
                PhysicsCommand::EditTiles(ColliderId(1), vec![TileEdit { at: door, solid }]),
                PhysicsCommand::SetVelocity(
                    BodyId(2),
                    Velocity {
                        linear: v(120, 0),
                        angular: Fx::ZERO,
                    },
                ),
            ])
            .unwrap();
        let [x, _] = config
            .relative_raw(world.body(BodyId(2)).unwrap().pose.position)
            .unwrap();
        assert_eq!(x <= 32_768 + 256, solid);
    }
}
