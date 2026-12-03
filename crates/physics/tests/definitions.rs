use physics::*;

#[test]
fn rejects_zero_mass_unsorted_tiles_and_transformed_static_grids() {
    let config = PhysicsConfig::default();
    let mut body = BodyDef {
        pose: Pose::default(),
        velocity: Velocity::default(),
        kind: BodyKind::Dynamic {
            mass: Fx::ZERO,
            inertia: Fx::ONE,
            ccd: false,
            can_sleep: true,
        },
    };
    assert!(config.validate_body(body).is_err());
    body.kind = BodyKind::Static;
    let a = TileCoord { x: -2, y: 0 };
    let b = TileCoord { x: -1, y: 0 };
    let mut collider = ColliderDef {
        body: BodyId(1),
        local_pose: LocalPose::default(),
        shape: ColliderShape::TileMap {
            bounds: TileRect {
                min: a,
                size: [2, 1],
            },
            solid: vec![b, a],
        },
        filter: CollisionFilter::ALL,
        material: Material::default(),
        kind: ColliderKind::Solid,
    };
    assert!(config.validate_collider(&collider, body).is_err());
    if let ColliderShape::TileMap { solid, .. } = &mut collider.shape {
        solid.reverse();
    }
    assert!(config.validate_collider(&collider, body).is_ok());
    collider.local_pose.offset.x = Fx(1);
    assert!(config.validate_collider(&collider, body).is_err());
    collider.local_pose = LocalPose::default();
    body.pose.rotation = Angle(1);
    assert!(config.validate_collider(&collider, body).is_err());
}
