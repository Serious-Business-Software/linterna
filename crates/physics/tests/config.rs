use fixed::{Fx, Vec2Fx, WorldPos};
use physics::{ConvexShape, PhysicsConfig, PhysicsError};

#[test]
fn validates_profile_limits_and_rebases_with_checked_arithmetic() {
    let mut config = PhysicsConfig {
        origin: WorldPos {
            chunk: [500_000, -500_000],
            local: [Fx(-1), Fx(0)],
        },
        ..PhysicsConfig::default()
    };
    let validated = config.validate().unwrap();
    assert_eq!(validated.origin.chunk, [499_999, -500_000]);
    assert_eq!(
        validated
            .relative_raw(WorldPos {
                local: [Fx(1), Fx(0)],
                ..config.origin
            })
            .unwrap(),
        [2, 0]
    );
    assert_eq!(
        validated
            .relative_raw(WorldPos {
                chunk: [499_983, -500_000],
                ..validated.origin
            })
            .unwrap(),
        [-1_073_741_824, 0]
    );
    assert!(validated.relative_raw(WorldPos::default()).is_err());
    config.origin.chunk[0] = i32::MIN;
    assert!(config.validate().is_err());
    let mut config = PhysicsConfig::default();
    config.limits.max_motion = Fx::from_int(65);
    assert!(config.validate().is_err());
    config.limits.max_motion = Fx::ONE;
    config.tick_hz = 0;
    assert!(config.validate().is_err());
}

#[test]
fn polygon_validation_requires_a_canonical_strict_convex_hull() {
    let config = PhysicsConfig::default();
    let x = Vec2Fx::new(Fx::ONE, Fx::ZERO);
    let y = Vec2Fx::new(Fx::ZERO, Fx::ONE);
    let xy = Vec2Fx::new(Fx::ONE, Fx::ONE);
    let zero = Vec2Fx::ZERO;
    let polygon = |vertices| ConvexShape::Polygon { vertices };
    assert_eq!(
        config.validate_shape(&polygon(vec![zero, x, xy, y])),
        Ok(())
    );
    for vertices in [
        vec![y, xy, x, zero],
        vec![x, xy, y, zero],
        vec![zero, x, x, y],
        vec![zero, x, Vec2Fx::new(Fx::from_int(2), Fx::ZERO), y],
        vec![zero, x, Vec2Fx::new(Fx(10), Fx(10)), xy, y],
    ] {
        assert!(matches!(
            config.validate_shape(&polygon(vertices)),
            Err(PhysicsError::InvalidValue(_))
        ));
    }
}
