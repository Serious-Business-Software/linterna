//! Filtering and committed sensor edges for tile map colliders.

use physics::*;

fn half() -> Fx {
    Fx::ONE.div(Fx::from_int(2))
}

fn quarter() -> Fx {
    Fx::ONE.div(Fx::from_int(4))
}

fn tile(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

fn bounds(min: TileCoord, size: [u32; 2]) -> TileRect {
    TileRect { min, size }
}

fn view(id: u64, body: u64, layers: u32, mask: u32, kind: ColliderKind) -> ColliderView {
    ColliderView {
        id: ColliderId(id),
        body: BodyId(body),
        filter: CollisionFilter { layers, mask },
        kind,
    }
}

fn def(layers: u32, mask: u32, kind: ColliderKind) -> ColliderDef {
    ColliderDef {
        body: BodyId(1),
        local_pose: LocalPose::default(),
        shape: ColliderShape::TileMap {
            bounds: bounds(tile(0, 0), [1, 1]),
            solid: vec![tile(0, 0)],
        },
        filter: CollisionFilter { layers, mask },
        material: Material::default(),
        kind,
    }
}

fn circle(center: Vec2Fx) -> Convex {
    place_shape(
        &ConvexShape::Circle { radius: quarter() },
        center,
        Angle(0),
        LocalPose::default(),
    )
}

fn filter() -> QueryFilter {
    QueryFilter {
        collision: CollisionFilter::ALL,
        exclude_body: None,
        include_sensors: false,
        include_one_way: false,
    }
}

#[test]
fn tile_collider_views_use_the_shared_pair_and_query_rules() {
    let tile = ColliderView::from_def(ColliderId(3), BodyId(3), &def(2, 3, ColliderKind::Solid));
    let solid = view(1, 1, 1, 2, ColliderKind::Solid);
    assert!(solid_pair(solid, tile));
    assert!(solid_pair(tile, solid));
    assert!(!solid_pair(tile, view(2, 2, 4, 1, ColliderKind::Solid)));
    assert!(!solid_pair(tile, view(2, 3, 1, 2, ColliderKind::Sensor)));

    let sensor = ColliderView::from_def(ColliderId(4), BodyId(4), &def(2, 3, ColliderKind::Sensor));
    assert!(sensor_pair(sensor, tile));
    let mut query = QueryFilter {
        collision: CollisionFilter { layers: 1, mask: 2 },
        ..filter()
    };
    assert!(query_pair(query, tile));
    assert!(!query_pair(query, sensor));
    query.include_sensors = true;
    assert!(query_pair(query, sensor));
    query.exclude_body = Some(BodyId(3));
    assert!(!query_pair(query, tile));
}

#[test]
fn convex_sensors_enter_and_exit_tile_occupancy_on_commit() {
    let shape = circle(Vec2Fx::new(half(), half()));
    let sensor = SensorCandidate {
        collider: view(1, 1, 1, 1, ColliderKind::Sensor),
        shape: &shape,
    };
    let solid = [tile(0, 0)];
    let tile_sensor = TileSensorCandidate::new(
        view(2, 2, 1, 1, ColliderKind::Solid),
        bounds(tile(0, 0), [1, 1]),
        &solid,
    );
    let empty = TileSensorCandidate::new(
        view(2, 2, 1, 1, ColliderKind::Solid),
        bounds(tile(0, 0), [1, 1]),
        &[],
    );
    let closed = SensorSet::gather_with_tiles(&[sensor], &[tile_sensor]);
    assert_eq!(
        closed.pairs().collect::<Vec<_>>(),
        vec![(ColliderId(1), ColliderId(2))]
    );
    assert_eq!(
        SensorSet::empty().transitions(&closed),
        vec![SensorEvent {
            pair: [ColliderId(1), ColliderId(2)],
            edge: SensorEdge::Enter
        }]
    );
    let opened = SensorSet::gather_with_tiles(&[sensor], &[empty]);
    assert_eq!(
        closed.transitions(&opened),
        vec![SensorEvent {
            pair: [ColliderId(1), ColliderId(2)],
            edge: SensorEdge::Exit
        }]
    );
}

#[test]
fn tile_sensor_pairs_need_masks_and_positive_area_in_different_bodies() {
    let solid = [tile(0, 0)];
    let sensor = TileSensorCandidate::new(
        view(1, 1, 1, 2, ColliderKind::Sensor),
        bounds(tile(0, 0), [1, 1]),
        &solid,
    );
    let solid_tile = TileSensorCandidate::new(
        view(2, 2, 2, 1, ColliderKind::Solid),
        bounds(tile(0, 0), [1, 1]),
        &solid,
    );
    assert_eq!(
        SensorSet::gather_with_tiles(&[], &[sensor, solid_tile]).len(),
        1
    );

    let same_body = TileSensorCandidate::new(
        view(2, 1, 2, 1, ColliderKind::Solid),
        bounds(tile(0, 0), [1, 1]),
        &solid,
    );
    assert!(SensorSet::gather_with_tiles(&[], &[sensor, same_body]).is_empty());
    let blocked = TileSensorCandidate::new(
        view(2, 2, 4, 1, ColliderKind::Solid),
        bounds(tile(0, 0), [1, 1]),
        &solid,
    );
    assert!(SensorSet::gather_with_tiles(&[], &[sensor, blocked]).is_empty());

    let next = [tile(1, 0)];
    let adjacent = TileSensorCandidate::new(
        view(2, 2, 2, 1, ColliderKind::Solid),
        bounds(tile(1, 0), [1, 1]),
        &next,
    );
    assert!(SensorSet::gather_with_tiles(&[], &[sensor, adjacent]).is_empty());
}

#[test]
fn tile_sensor_edges_sort_by_pair_and_ignore_candidate_order() {
    let solid = [tile(0, 0)];
    let a = TileSensorCandidate::new(
        view(7, 7, 1, 1, ColliderKind::Sensor),
        bounds(tile(0, 0), [1, 1]),
        &solid,
    );
    let b = TileSensorCandidate::new(
        view(2, 2, 1, 1, ColliderKind::Solid),
        bounds(tile(0, 0), [1, 1]),
        &solid,
    );
    let c = TileSensorCandidate::new(
        view(4, 4, 1, 1, ColliderKind::Sensor),
        bounds(tile(0, 0), [1, 1]),
        &solid,
    );
    let forward = SensorSet::gather_with_tiles(&[], &[a, b, c]);
    let backward = SensorSet::gather_with_tiles(&[], &[c, b, a]);
    assert_eq!(forward, backward);
    assert_eq!(
        SensorSet::empty().transitions(&forward),
        vec![
            SensorEvent {
                pair: [ColliderId(2), ColliderId(4)],
                edge: SensorEdge::Enter
            },
            SensorEvent {
                pair: [ColliderId(2), ColliderId(7)],
                edge: SensorEdge::Enter
            },
            SensorEvent {
                pair: [ColliderId(4), ColliderId(7)],
                edge: SensorEdge::Enter
            },
        ]
    );
}
