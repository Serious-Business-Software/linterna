use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use physics3d::{
    Body3dId, Collider3dId, CollisionFilter, Joint3dId, Physics3dBackend, Physics3dConfig,
    Physics3dError, Physics3dEvent, Pose3, Velocity3,
};

fn _accepts_backend<B: Physics3dBackend>(w: &mut B) {
    let _ = w.step();
}

#[test]
fn physics3d_config_validates_tick_rate_and_origin() {
    let unbased = WorldPos3 {
        chunk: [0, 0, 0],
        local: [Fx::from_int(2048), Fx::ZERO, Fx::from_int(-5)],
    };
    let cfg = Physics3dConfig::standard(60, unbased);
    assert_eq!(cfg.tick_hz, 60);
    assert_eq!(cfg.origin, unbased.rebase());
    assert_eq!(
        cfg.gravity,
        Vec3Fx::new(Fx::ZERO, Fx::ratio(-981, 100), Fx::ZERO)
    );
    assert!(cfg.validate().is_ok());

    let encoded = serde_json::to_string(&cfg).expect("serialize config");
    let decoded: Physics3dConfig = serde_json::from_str(&encoded).expect("deserialize config");
    assert_eq!(decoded, cfg);

    let mut bad = cfg.clone();
    bad.tick_hz = 0;
    assert_eq!(bad.validate(), Err(Physics3dError::InvalidTickRate));

    let pose = Pose3 {
        position: WorldPos3::ORIGIN,
        rotation: QuatFx::IDENTITY,
    };
    let vel = Velocity3::default();
    assert_eq!(Body3dId(1), Body3dId(1));
    assert_eq!(Collider3dId(2), Collider3dId(2));
    assert_eq!(Joint3dId(3), Joint3dId(3));
    assert_eq!(pose.rotation, QuatFx::IDENTITY);
    assert_eq!(vel.linear, Vec3Fx::ZERO);

    let ev = Physics3dEvent::Contact {
        a: Collider3dId(1),
        b: Collider3dId(2),
        normal: Vec3Fx::Y,
        impulse: Fx::from_int(4),
    };
    let ev_json = serde_json::to_string(&ev).expect("serialize event");
    let ev_back: Physics3dEvent = serde_json::from_str(&ev_json).expect("deserialize event");
    assert_eq!(ev_back, ev);

    let l1 = CollisionFilter {
        layers: 0b01,
        mask: 0b10,
    };
    let l2 = CollisionFilter {
        layers: 0b10,
        mask: 0b01,
    };
    let l3 = CollisionFilter {
        layers: 0b10,
        mask: 0b10,
    };
    assert!(l1.allows(l2));
    assert!(!l1.allows(l3));
}
