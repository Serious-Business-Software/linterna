//! Operation counters for the shapes and streaming benchmark (shapes and maps contract, test 54
//! support, SB-15b): `SolverStats::pairs_tested` counts the broad-phase candidate pairs the
//! narrow phase examined, and `ShapeLayer::index_visits` counts the index nodes a query visits.

use std::sync::Arc;

use physics::*;
use world::WorldAabb;
use world::shapes::*;

fn w(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn rect(x0: i32, y0: i32, x1: i32, y1: i32) -> Shape {
    let outer = vec![w(x0, y0), w(x1, y0), w(x1, y1), w(x0, y1)];
    let geometry = WorldGeometry::Filled {
        outer,
        holes: Vec::new(),
    };
    Shape::from_world(ShapeClass(1), ShapeFlags::SOLID, 0, geometry).unwrap()
}

fn body(id: u64, kind: BodyKind, y: i32, half_width: Fx) -> [PhysicsCommand; 2] {
    let half = Vec2Fx::new(half_width, Fx::ONE.div(Fx::from_int(2)));
    [
        PhysicsCommand::InsertBody(
            BodyId(id),
            BodyDef {
                kind,
                pose: Pose {
                    position: w(0, y),
                    rotation: Angle(0),
                },
                velocity: Velocity::default(),
            },
        ),
        PhysicsCommand::InsertCollider(
            ColliderId(id),
            ColliderDef {
                body: BodyId(id),
                local_pose: LocalPose::default(),
                shape: ColliderShape::Convex(ConvexShape::Box { half_extents: half }),
                filter: CollisionFilter::ALL,
                material: Material::default(),
                kind: ColliderKind::Solid,
            },
        ),
    ]
}

#[test]
fn solver_and_layer_count_their_operations() {
    // A box resting on a static slab: one broad-phase pair per tick, none once it is alone.
    let factory = Arc::new(FixedFactory::default());
    let mut world =
        PhysicsWorld::new(factory, fixed_backend_id(), PhysicsConfig::default()).unwrap();
    let mut setup: Vec<PhysicsCommand> = body(1, BodyKind::Static, 0, Fx::from_int(8)).into();
    let dynamic = BodyKind::Dynamic {
        mass: Fx::ONE,
        inertia: Fx::ONE,
        ccd: false,
        can_sleep: false,
    };
    setup.extend(body(2, dynamic, 1, Fx::ONE.div(Fx::from_int(2))));
    let first = world.step(&setup).unwrap();
    assert_eq!(first.solver.pairs_tested, 1);
    let next = world.step(&[]).unwrap();
    assert_eq!(next.solver.pairs_tested, 1);
    world
        .step(&[PhysicsCommand::RemoveBody(BodyId(1))])
        .unwrap();
    assert_eq!(world.step(&[]).unwrap().solver.pairs_tested, 0);

    // Index nodes: each occupied 256-unit cell read plus each ID it holds, base and overlay.
    let base = ShapeBase::new(vec![(ShapeId(1), rect(0, 0, 10, 10))]).unwrap();
    let mut layer = ShapeLayer::with_base(Arc::new(base));
    let near = WorldAabb::new(w(1, 1), w(2, 2)).unwrap();
    assert_eq!(layer.index_visits(near), 2);
    layer.insert(rect(20, 0, 30, 10)).unwrap();
    assert_eq!(layer.index_visits(near), 4);
    let far = WorldAabb::new(w(600, 600), w(601, 601)).unwrap();
    assert_eq!(layer.index_visits(far), 0);
    // A box spanning more rows than occupied cells scans every occupied cell once.
    let tall = WorldAabb::new(w(-1000, -1000), w(1000, 1000)).unwrap();
    assert_eq!(layer.index_visits(tall), 3 + 3);
}
