use fixed::{Fx, Vec2Fx};
use physics::{Angle, CollisionFilter, Material};

#[test]
fn common_value_rules_are_fixed_and_directional() {
    let a = CollisionFilter { layers: 1, mask: 2 };
    let b = CollisionFilter { layers: 2, mask: 0 };
    assert!(!a.allows(b));
    assert!(a.allows(CollisionFilter { mask: 1, ..b }));
    let low = Material {
        friction: Fx(4),
        restitution: Fx(5),
    };
    let high = Material {
        friction: Fx(6),
        restitution: Fx(7),
    };
    assert_eq!(
        low.mix(high),
        Material {
            friction: Fx(4),
            restitution: Fx(7)
        }
    );
    assert_eq!(Angle(u32::MAX).wrapping_add(Angle(1)), Angle(0));
    assert_eq!(physics::Velocity::default().linear, Vec2Fx::ZERO);
}
