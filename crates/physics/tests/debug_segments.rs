//! Debug segment output reads committed topology and never changes state, hashes, or results.

use physics::*;

fn units(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn body(id: u64, kind: BodyKind, at: WorldPos) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind,
            pose: Pose {
                position: at,
                rotation: Angle(0),
            },
            velocity: Velocity::default(),
        },
    )
}

fn collider(id: u64, owner: u64, shape: ConvexShape) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(owner),
            local_pose: LocalPose::default(),
            shape: ColliderShape::Convex(shape),
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::Solid,
        },
    )
}

fn circle() -> ConvexShape {
    ConvexShape::Circle {
        radius: Fx(Fx::ONE.0 / 2),
    }
}

fn floor() -> ConvexShape {
    ConvexShape::Box {
        half_extents: Vec2Fx::new(Fx::from_int(2), Fx(32_768)),
    }
}

fn setup() -> Vec<PhysicsCommand> {
    vec![
        body(1, BodyKind::Static, units(0, 0)),
        body(2, BodyKind::Kinematic, units(2, 1)),
        collider(1, 1, floor()),
        collider(2, 2, circle()),
        PhysicsCommand::InsertJoint(
            JointId(1),
            JointDef {
                bodies: [BodyId(1), BodyId(2)],
                anchors: [Vec2Fx::ZERO, Vec2Fx::ZERO],
                collide_connected: false,
                kind: JointKind::Distance { length: Fx::ONE },
            },
        ),
    ]
}

struct Segments(Vec<DebugSegment>);

impl Segments {
    fn new() -> Self {
        Self(Vec::new())
    }
}

impl DebugSink for Segments {
    fn segment(&mut self, segment: DebugSegment) {
        self.0.push(segment);
    }
}

fn staged() -> (PhysicsConfig, CommandState) {
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..PhysicsConfig::default()
    };
    let state = CommandState::default()
        .stage(&config, &setup())
        .expect("valid setup")
        .state;
    (config, state)
}

fn movement(delta: Vec2Fx) -> CharacterMove {
    CharacterMove {
        collider: ColliderId(2),
        delta,
        skin: Fx(128),
        min_ground_dot: Fx(46_341),
        max_step_height: Fx(32_768),
        min_step_depth: Fx(16_384),
        snap_down: Fx(8192),
        drop_through: None,
    }
}

#[test]
fn drawing_debug_segments_leaves_state_and_results_unchanged() {
    let (config, state) = staged();
    let bytes = state.encode().expect("topology encodes");
    let hash = hash_command_state(&bytes);
    let mut before = Segments::new();
    debug_draw_state(&config, &state, DebugFlags::ALL, &mut before);
    assert!(!before.0.is_empty(), "debug output is not empty");
    let mut again = Segments::new();
    debug_draw_state(&config, &state, DebugFlags::ALL, &mut again);
    assert_eq!(before.0, again.0);
    assert_eq!(state.encode().expect("topology encodes"), bytes);
    assert_eq!(hash_command_state(&bytes), hash);

    let request = movement(Vec2Fx::new(Fx::ZERO, Fx::from_int(3)));
    let first = move_character(&config, &state, &request).expect("character moves");
    let mut drawn = Segments::new();
    debug_draw_state(&config, &state, DebugFlags::ALL, &mut drawn);
    let second = move_character(&config, &state, &request).expect("character moves");
    assert_eq!(first, second);
}

#[test]
fn debug_categories_emit_their_own_segments_in_stable_order() {
    let (config, state) = staged();
    let count = |flags: DebugFlags| {
        let mut segments = Segments::new();
        debug_draw_state(&config, &state, flags, &mut segments);
        segments.0
    };
    let shapes = count(DebugFlags::SHAPES);
    let bounds = count(DebugFlags::BOUNDS);
    let joints = count(DebugFlags::JOINTS);
    let contacts = count(DebugFlags::CONTACTS);
    let sleeping = count(DebugFlags::SLEEPING);
    assert_eq!(shapes.len(), 4 + 16);
    assert_eq!(bounds.len(), 4 + 4);
    assert_eq!(joints.len(), 1);
    assert!(contacts.is_empty());
    assert!(sleeping.is_empty());
    assert!(shapes.iter().all(|s| s.kind == DebugKind::Shape));
    assert_eq!(
        shapes[0].start,
        WorldPos::from_units(Fx(-131_072), Fx(-32_768))
    );
    assert_eq!(
        shapes[0].end,
        WorldPos::from_units(Fx(131_072), Fx(-32_768))
    );
    assert!(bounds.iter().all(|s| s.kind == DebugKind::Bounds));
    assert_eq!(joints[0].kind, DebugKind::Joint);
    assert_eq!(joints[0].start, units(0, 0));
    assert_eq!(joints[0].end, units(2, 1));
    let mut all = Segments::new();
    debug_draw_state(&config, &state, DebugFlags::ALL, &mut all);
    assert_eq!(all.0.len(), shapes.len() + bounds.len() + joints.len());
    assert_eq!(&all.0[..shapes.len()], &shapes[..]);
}
