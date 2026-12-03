use physics::scripted::{Frame, Query, ScriptedFactory, Transition};
use physics::*;

pub fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

pub fn pose(x: i32, y: i32) -> Pose {
    Pose {
        position: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
        ..Pose::default()
    }
}

pub fn place(x: Fx, y: Fx) -> WorldPos {
    WorldPos::from_units(x, y)
}

pub fn dynamic(ccd: bool) -> BodyKind {
    BodyKind::Dynamic {
        mass: Fx::ONE,
        inertia: Fx::ONE,
        ccd,
        can_sleep: true,
    }
}

pub fn body(id: u64, kind: BodyKind, pose: Pose) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind,
            pose,
            velocity: Velocity::default(),
        },
    )
}

pub fn circle() -> ConvexShape {
    ConvexShape::Circle {
        radius: Fx(Fx::ONE.0 / 2),
    }
}

pub fn collider(id: u64, shape: ConvexShape) -> ColliderDef {
    ColliderDef {
        body: BodyId(id),
        local_pose: LocalPose::default(),
        shape: ColliderShape::Convex(shape),
        filter: CollisionFilter::ALL,
        material: Material::default(),
        kind: ColliderKind::Solid,
    }
}

pub fn attach(id: u64, shape: ConvexShape) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(ColliderId(id), collider(id, shape))
}

pub fn tile_map(id: u64, min: TileCoord, size: [u32; 2], solid: Vec<TileCoord>) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            shape: ColliderShape::TileMap {
                bounds: TileRect { min, size },
                solid,
            },
            ..collider(id, circle())
        },
    )
}

pub fn filter() -> QueryFilter {
    QueryFilter {
        collision: CollisionFilter::ALL,
        exclude_body: None,
        include_sensors: false,
        include_one_way: false,
    }
}

pub fn ray(start: WorldPos, delta: Vec2Fx) -> Query {
    Query::Ray {
        start,
        delta,
        filter: filter(),
    }
}

pub fn hit(id: u64, toi: Fx, normal: Option<Vec2Fx>) -> Hit {
    Hit {
        collider: ColliderId(id),
        toi,
        normal,
        tile: None,
    }
}

pub fn view(pose: Pose, linear: Vec2Fx, sleeping: bool) -> BodyState {
    BodyState {
        pose,
        velocity: Velocity {
            linear,
            angular: Fx::ZERO,
        },
        sleeping,
    }
}

pub fn event(a: u64, b: u64, edge: SensorEdge) -> SensorEvent {
    SensorEvent {
        pair: [ColliderId(a), ColliderId(b)],
        edge,
    }
}

pub struct Step {
    pub commands: Vec<PhysicsCommand>,
    pub frame: Frame,
    pub removed: Vec<BodyId>,
    pub rejected: Vec<Vec<PhysicsCommand>>,
}

impl Step {
    pub fn new(commands: Vec<PhysicsCommand>) -> Self {
        Self {
            commands,
            frame: Frame::default(),
            removed: vec![],
            rejected: vec![],
        }
    }
}

pub struct Case {
    pub config: PhysicsConfig,
    pub steps: Vec<Step>,
    pub quality: fn(&Registry<'_>, &BackendId),
}

impl Case {
    pub fn new(steps: Vec<Step>) -> Self {
        Self {
            config: PhysicsConfig {
                gravity: Vec2Fx::ZERO,
                ..PhysicsConfig::default()
            },
            steps,
            quality: |_, _| (),
        }
    }

    pub fn tape(&self) -> Vec<Frame> {
        let mut frames = vec![Frame::default()];
        for step in &self.steps {
            let next = frames.len() as u32;
            frames.last_mut().unwrap().transitions.push(Transition {
                commands: step.commands.clone(),
                next,
            });
            frames.push(step.frame.clone());
        }
        frames
    }

    pub fn verify(&self, registry: &Registry<'_>) {
        for id in registry.ids() {
            let mut world = registry.create(id, &self.config).unwrap();
            let mut mirror = registry.create(id, &self.config).unwrap();
            assert_eq!(world.snapshot(), mirror.snapshot());
            for (i, step) in self.steps.iter().enumerate() {
                let snapshot = world.snapshot();
                for rejected in &step.rejected {
                    assert!(
                        world.step(rejected).is_err(),
                        "unexpectedly accepted {rejected:?}"
                    );
                    assert_eq!(world.snapshot(), snapshot);
                }
                let actual = world.step(&step.commands).unwrap();
                assert_eq!(actual, mirror.step(&step.commands).unwrap());
                assert_eq!(actual.tick, i as u64 + 1);
                assert_eq!(actual.sensors, step.frame.sensors);
                assert_eq!(actual.characters, step.frame.characters);
                assert_eq!(actual.ccd_clamped, step.frame.ccd_clamped);
                let after = world.snapshot();
                assert_eq!(after, mirror.snapshot());
                assert_eq!(world.state_hash(), mirror.state_hash());
                for &(id, expected) in &step.frame.bodies {
                    assert_eq!(
                        world.body(id),
                        Some(expected),
                        "body {id:?} at tick {}",
                        actual.tick
                    );
                }
                for &removed in &step.removed {
                    assert_eq!(world.body(removed), None);
                }
                for (query, expected) in &step.frame.queries {
                    let actual = match query {
                        Query::Ray {
                            start,
                            delta,
                            filter,
                        } => world.raycast(*start, *delta, *filter),
                        Query::Shape {
                            shape,
                            start,
                            delta,
                            filter,
                        } => world.shape_cast(shape, *start, *delta, *filter),
                    };
                    assert_eq!(actual.unwrap(), *expected, "{query:?}");
                }
                if !step.frame.debug.is_empty() {
                    let mut drawn = Segments(Vec::new());
                    world.debug_draw(DebugFlags::ALL, &mut drawn);
                    let mut again = Segments(Vec::new());
                    world.debug_draw(DebugFlags::ALL, &mut again);
                    assert_eq!(again.0, drawn.0);
                    let mut none = Segments(Vec::new());
                    world.debug_draw(DebugFlags::default(), &mut none);
                    assert!(none.0.is_empty());
                    for expected in &step.frame.debug {
                        assert!(drawn.0.iter().any(|segment| segment.kind == expected.kind));
                        let mut selected = Segments(Vec::new());
                        world.debug_draw(DebugFlags::for_kind(expected.kind), &mut selected);
                        assert!(
                            selected
                                .0
                                .iter()
                                .any(|segment| segment.kind == expected.kind)
                        );
                        assert!(
                            selected
                                .0
                                .iter()
                                .all(|segment| segment.kind == expected.kind)
                        );
                    }
                }
                assert_eq!(world.snapshot(), after);
                assert_eq!(world.state_hash(), mirror.state_hash());
                world.restore(&after).unwrap();
                assert_eq!(world.snapshot(), after);
            }
            (self.quality)(registry, id);
        }
    }
}

#[allow(dead_code)]
pub fn scripted(name: &str, case: Case) {
    let id = BackendId::new(name, 1, 1);
    let factory = ScriptedFactory::new(id.clone(), case.tape()).unwrap();
    let mut registry = Registry::default();
    registry.register(id, &factory).unwrap();
    case.verify(&registry);
}

struct Segments(Vec<DebugSegment>);

impl DebugSink for Segments {
    fn segment(&mut self, segment: DebugSegment) {
        self.0.push(segment);
    }
}
