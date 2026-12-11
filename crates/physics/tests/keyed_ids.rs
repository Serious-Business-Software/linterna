//! Test 7, part a (shapes and maps contract, fixed rule 6): keyed IDs skip the high-water rule,
//! may come back after removal, are refused while live and never join a joint. Part b, on the
//! fixed backend, is `keyed_fixed_backend.rs`.

use physics::keyed::*;
use physics::*;
use world::ChunkCoord;
use world::shapes::ShapeId;

fn u(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn body(kind: BodyKind, x: i32, y: i32) -> BodyDef {
    BodyDef {
        kind,
        pose: Pose {
            position: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
            rotation: Angle(0),
        },
        velocity: Velocity::default(),
    }
}

fn dynamic() -> BodyKind {
    BodyKind::Dynamic {
        mass: Fx::ONE,
        inertia: Fx::ONE,
        ccd: false,
        can_sleep: true,
    }
}

fn square(owner: BodyId, kind: ColliderKind) -> ColliderDef {
    ColliderDef {
        body: owner,
        local_pose: LocalPose::default(),
        shape: ColliderShape::Convex(ConvexShape::Aabb {
            half_extents: u(1, 1),
        }),
        filter: CollisionFilter::ALL,
        material: Material::default(),
        kind,
    }
}

fn joint(bodies: [BodyId; 2]) -> JointDef {
    JointDef {
        bodies,
        anchors: [u(0, 0), u(0, 0)],
        kind: JointKind::Distance {
            length: Fx::from_int(2),
        },
        collide_connected: false,
    }
}

fn stage(state: &CommandState, commands: &[PhysicsCommand]) -> Result<CommandState, PhysicsError> {
    Ok(state.stage(&PhysicsConfig::default(), commands)?.state)
}

#[test]
fn keyed_ids_skip_high_water_and_never_double_insert() {
    use PhysicsCommand::*;
    let key = chunk_tiles(3, ChunkCoord { x: -1, y: 2 }).unwrap();
    let piece = shape_collider(0, ShapeId(7), 1, 2).unwrap();

    // Keyed inserts skip the high-water rule and leave the marks alone.
    let start = stage(
        &CommandState::default(),
        &[
            InsertBody(BodyId(5), body(dynamic(), 0, 4)),
            InsertBody(STREAM_BODY, body(BodyKind::Static, 0, 0)),
            InsertCollider(key, square(STREAM_BODY, ColliderKind::Solid)),
            InsertCollider(piece, square(STREAM_BODY, ColliderKind::Sensor)),
            InsertCollider(ColliderId(9), square(BodyId(5), ColliderKind::Solid)),
        ],
    )
    .unwrap();
    assert_eq!(start.high_water(), [5, 9, 0]);
    assert!(start.is_extended());

    // A live keyed insert rejects the whole batch.
    let again = InsertCollider(key, square(STREAM_BODY, ColliderKind::Solid));
    assert!(matches!(
        stage(&start, std::slice::from_ref(&again)),
        Err(PhysicsError::InvalidCommand(_))
    ));
    assert!(matches!(
        stage(
            &start,
            &[InsertBody(STREAM_BODY, body(BodyKind::Static, 0, 0))]
        ),
        Err(PhysicsError::InvalidCommand(_))
    ));
    // Remove and insert again, in one batch or across two.
    let same = stage(&start, &[RemoveCollider(key), again.clone()]).unwrap();
    assert!(same.collider(key).is_some());
    let gone = stage(&start, &[RemoveCollider(key)]).unwrap();
    assert!(gone.collider(key).is_none());
    assert!(stage(&gone, &[again]).unwrap().collider(key).is_some());
    // Unkeyed IDs keep the high-water rule.
    assert!(stage(&gone, &[RemoveCollider(ColliderId(9))]).is_ok());
    let stale = InsertCollider(ColliderId(9), square(BodyId(5), ColliderKind::Solid));
    assert!(
        stage(
            &stage(&gone, &[RemoveCollider(ColliderId(9))]).unwrap(),
            &[stale]
        )
        .is_err()
    );

    // Joints never name a keyed body, and a joint ID is never keyed.
    for (id, bodies) in [
        (JointId(1), [BodyId(5), STREAM_BODY]),
        (JointId(KEYED | 1), [BodyId(5), BodyId(6)]),
    ] {
        let batch = [
            InsertBody(BodyId(6), body(dynamic(), 3, 4)),
            InsertJoint(id, joint(bodies)),
        ];
        assert!(matches!(
            stage(&start, &batch),
            Err(PhysicsError::InvalidCommand(_))
        ));
    }

    // LNCX holds keyed IDs above the high-water marks and round-trips exactly.
    let bytes = start.encode().unwrap();
    assert_eq!(&bytes[..4], b"LNCX");
    let decoded = CommandState::decode(&bytes).unwrap();
    assert_eq!(decoded, start);
    assert_eq!(decoded.encode().unwrap(), bytes);
    let plain = stage(
        &CommandState::default(),
        &[InsertBody(BodyId(1), body(dynamic(), 0, 0))],
    )
    .unwrap();
    assert!(!plain.is_extended());
    assert_eq!(&plain.encode().unwrap()[..4], b"LNCS");

    // Layer bits, chunk extremes and shape fields decode back exactly.
    let limit = 1 << 27;
    for (layer, chunk) in [
        (0, ChunkCoord { x: 0, y: 0 }),
        (
            MAX_LAYER,
            ChunkCoord {
                x: -limit,
                y: limit - 1,
            },
        ),
        (
            5,
            ChunkCoord {
                x: limit - 1,
                y: -limit,
            },
        ),
        (9, ChunkCoord { x: -1, y: -1 }),
    ] {
        let id = chunk_tiles(layer, chunk).unwrap();
        assert!(is_keyed(id.0));
        assert_eq!(id.0 >> 56 & 0xf, u64::from(layer));
        assert_eq!(
            decode_collider(id),
            Some(KeyedCollider::ChunkTiles { layer, chunk })
        );
    }
    assert_eq!(key.0, KEYED | 1 << 60 | 3 << 56 | 0x0fff_ffff << 28 | 2);
    for (layer, shape, ring, piece) in [(0, u32::MAX, 511, 32_767), (MAX_LAYER, 1, 0, 0)] {
        let id = shape_collider(layer, ShapeId(shape), ring, piece).unwrap();
        assert_eq!(
            decode_collider(id),
            Some(KeyedCollider::ShapePiece {
                layer,
                shape: ShapeId(shape),
                ring,
                piece
            })
        );
    }
    assert_eq!(piece.0, KEYED | 2 << 60 | 7 << 24 | 1 << 15 | 2);
    let invalid = |result: Result<ColliderId, PhysicsError>| {
        matches!(result, Err(PhysicsError::InvalidValue(_)))
    };
    assert!(invalid(chunk_tiles(16, ChunkCoord { x: 0, y: 0 })));
    assert!(invalid(chunk_tiles(0, ChunkCoord { x: limit, y: 0 })));
    assert!(invalid(chunk_tiles(
        0,
        ChunkCoord {
            x: 0,
            y: -limit - 1
        }
    )));
    assert!(invalid(shape_collider(16, ShapeId(1), 0, 0)));
    assert!(invalid(shape_collider(0, ShapeId(1), 512, 0)));
    assert!(invalid(shape_collider(0, ShapeId(1), 0, 32_768)));
    assert_eq!(decode_collider(ColliderId(9)), None);
    assert_eq!(decode_collider(ColliderId(KEYED)), None);
    assert_eq!(STREAM_BODY, BodyId(KEYED));

    // A same-batch reinsert is a new collider: its sensor pairs leave and enter again.
    let batch = [
        RemoveCollider(piece),
        RemoveCollider(ColliderId(9)),
        InsertCollider(piece, square(STREAM_BODY, ColliderKind::Sensor)),
    ];
    let again = reinserted(&batch);
    assert_eq!(again.iter().copied().collect::<Vec<_>>(), vec![piece]);
    let sensor = place_shape(
        &ConvexShape::Aabb {
            half_extents: u(1, 1),
        },
        u(0, 0),
        Angle(0),
        LocalPose::default(),
    );
    let view = |id: ColliderId, owner: BodyId, kind: ColliderKind| ColliderView {
        id,
        body: owner,
        filter: CollisionFilter::ALL,
        kind,
    };
    let candidates = [
        SensorCandidate {
            collider: view(ColliderId(3), BodyId(5), ColliderKind::Solid),
            shape: &sensor,
        },
        SensorCandidate {
            collider: view(piece, STREAM_BODY, ColliderKind::Sensor),
            shape: &sensor,
        },
    ];
    let set = SensorSet::gather(&candidates);
    assert_eq!(set.len(), 1);
    let events = set.transitions_reinserted(&set, &again);
    let edges: Vec<_> = events
        .iter()
        .map(|event| (event.pair, event.edge))
        .collect();
    assert_eq!(
        edges,
        vec![
            ([ColliderId(3), piece], SensorEdge::Exit),
            ([ColliderId(3), piece], SensorEdge::Enter),
        ]
    );
    assert!(
        set.transitions_reinserted(&set, &Default::default())
            .is_empty()
    );
}
