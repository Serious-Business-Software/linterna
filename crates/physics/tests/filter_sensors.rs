//! Collision filtering and sensor overlap edges.

use physics::*;

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn half() -> Fx {
    Fx::ONE.div(Fx::from_int(2))
}

fn view(id: u64, body: u64, layers: u32, mask: u32, kind: ColliderKind) -> ColliderView {
    ColliderView {
        id: ColliderId(id),
        body: BodyId(body),
        filter: CollisionFilter { layers, mask },
        kind,
    }
}

fn solid(id: u64, body: u64, layers: u32, mask: u32) -> ColliderView {
    view(id, body, layers, mask, ColliderKind::Solid)
}

fn sensor(id: u64, body: u64, layers: u32, mask: u32) -> ColliderView {
    view(id, body, layers, mask, ColliderKind::Sensor)
}

fn circle(center: Vec2Fx, radius: Fx) -> Convex {
    place_shape(
        &ConvexShape::Circle { radius },
        center,
        Angle(0),
        LocalPose::default(),
    )
}

fn any() -> QueryFilter {
    QueryFilter {
        collision: CollisionFilter::ALL,
        exclude_body: None,
        include_sensors: false,
        include_one_way: false,
    }
}

#[test]
fn solid_pairs_need_two_solids_on_different_bodies_with_matching_masks() {
    let a = solid(1, 1, 1, 2);
    let b = solid(2, 2, 2, 1);
    assert!(solid_pair(a, b));
    assert!(solid_pair(b, a));
    assert!(!solid_pair(a, solid(3, 1, 2, 1)));
    assert!(!solid_pair(a, sensor(3, 2, 2, 1)));
    assert!(!solid_pair(a, solid(3, 2, 4, 1)));
    assert!(!solid_pair(a, solid(3, 2, 2, 4)));
    let one_way = view(
        3,
        2,
        2,
        1,
        ColliderKind::OneWay {
            local_normal: v(0, 1),
        },
    );
    assert!(solid_pair(a, one_way));
}

#[test]
fn sensor_pairs_need_one_sensor_and_matching_masks() {
    let a = sensor(1, 1, 1, 2);
    let b = sensor(2, 2, 2, 1);
    assert!(sensor_pair(a, b));
    assert!(sensor_pair(a, solid(3, 2, 2, 1)));
    assert!(sensor_pair(solid(3, 2, 2, 1), a));
    assert!(!sensor_pair(solid(1, 1, 1, 2), solid(3, 2, 2, 1)));
    assert!(!sensor_pair(a, sensor(3, 1, 2, 1)));
    assert!(!sensor_pair(a, solid(3, 2, 4, 1)));
}

#[test]
fn queries_honour_masks_exclusions_and_explicit_inclusions() {
    let plain = solid(1, 1, 1, 2);
    let mut filter = QueryFilter {
        collision: CollisionFilter { layers: 2, mask: 1 },
        ..any()
    };
    assert!(query_pair(filter, plain));
    assert!(!query_pair(filter, solid(2, 2, 4, 1)));
    assert!(!query_pair(filter, solid(2, 2, 1, 4)));
    filter.exclude_body = Some(BodyId(1));
    assert!(!query_pair(filter, plain));
    filter.exclude_body = None;
    assert!(!query_pair(filter, sensor(2, 2, 1, 2)));
    filter.include_sensors = true;
    assert!(query_pair(filter, sensor(2, 2, 1, 2)));
    let one_way = view(
        3,
        2,
        1,
        2,
        ColliderKind::OneWay {
            local_normal: v(0, 1),
        },
    );
    assert!(!query_pair(filter, one_way));
    filter.include_one_way = true;
    assert!(query_pair(filter, one_way));
}

/// The frozen `layers_sensors_and_removal_emit_sorted_edges` case, rebuilt on the kernel.
#[test]
fn sensor_edges_follow_the_committed_overlap_set() {
    let shapes = [
        circle(v(0, 0), half()),
        circle(v(0, 0), half()),
        circle(v(0, 0), half()),
    ];
    let candidates = [
        SensorCandidate {
            collider: sensor(1, 1, 1, 2),
            shape: &shapes[0],
        },
        SensorCandidate {
            collider: sensor(2, 2, 1, 2),
            shape: &shapes[1],
        },
        SensorCandidate {
            collider: solid(3, 3, 2, 1),
            shape: &shapes[2],
        },
    ];
    let first = SensorSet::gather(&candidates);
    assert_eq!(
        first.pairs().collect::<Vec<_>>(),
        vec![
            (ColliderId(1), ColliderId(3)),
            (ColliderId(2), ColliderId(3))
        ]
    );
    let entered = SensorSet::empty().transitions(&first);
    assert_eq!(
        entered,
        vec![
            SensorEvent {
                pair: [ColliderId(1), ColliderId(3)],
                edge: SensorEdge::Enter
            },
            SensorEvent {
                pair: [ColliderId(2), ColliderId(3)],
                edge: SensorEdge::Enter
            },
        ]
    );
    assert_eq!(first.transitions(&first), Vec::new());

    let mut filtered = candidates;
    filtered[1].collider = sensor(2, 2, 1, 0);
    let changed = SensorSet::gather(&filtered);
    assert_eq!(
        first.transitions(&changed),
        vec![SensorEvent {
            pair: [ColliderId(2), ColliderId(3)],
            edge: SensorEdge::Exit
        }]
    );
    let gone = SensorSet::gather(&filtered[1..2]);
    assert_eq!(gone.pairs().count(), 0);
    assert_eq!(
        changed.transitions(&gone),
        vec![SensorEvent {
            pair: [ColliderId(1), ColliderId(3)],
            edge: SensorEdge::Exit
        }]
    );
}

#[test]
fn sensor_overlap_needs_positive_area() {
    let touching = [circle(v(0, 0), Fx::ONE), circle(v(2, 0), Fx::ONE)];
    let candidates = [
        SensorCandidate {
            collider: sensor(1, 1, 1, 1),
            shape: &touching[0],
        },
        SensorCandidate {
            collider: solid(2, 2, 1, 1),
            shape: &touching[1],
        },
    ];
    assert_eq!(SensorSet::gather(&candidates).pairs().count(), 0);
    let overlapping = circle(Vec2Fx::new(Fx(131_071), Fx::ZERO), Fx::ONE);
    let candidates = [
        SensorCandidate {
            collider: sensor(1, 1, 1, 1),
            shape: &touching[0],
        },
        SensorCandidate {
            collider: solid(2, 2, 1, 1),
            shape: &overlapping,
        },
    ];
    assert_eq!(SensorSet::gather(&candidates).pairs().count(), 1);
}

#[test]
fn gathering_is_independent_of_candidate_order() {
    let shapes = [
        circle(v(0, 0), Fx::ONE),
        circle(Vec2Fx::new(Fx(32_768), Fx::ZERO), Fx::ONE),
        circle(v(6, 0), Fx::ONE),
    ];
    let all = [
        SensorCandidate {
            collider: sensor(7, 7, 1, 1),
            shape: &shapes[0],
        },
        SensorCandidate {
            collider: solid(4, 4, 1, 1),
            shape: &shapes[1],
        },
        SensorCandidate {
            collider: sensor(2, 2, 1, 1),
            shape: &shapes[2],
        },
    ];
    let forward = SensorSet::gather(&all);
    let backward = SensorSet::gather(&[all[2], all[1], all[0]]);
    assert_eq!(forward, backward);
    assert!(forward.contains(ColliderId(7), ColliderId(4)));
    assert!(forward.contains(ColliderId(4), ColliderId(7)));
    assert!(!forward.contains(ColliderId(2), ColliderId(7)));
    assert_eq!(
        forward.pairs().collect::<Vec<_>>(),
        vec![(ColliderId(4), ColliderId(7))]
    );
}
