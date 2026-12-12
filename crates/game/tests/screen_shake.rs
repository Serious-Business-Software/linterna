//! Screen shake is its own engine type: a still shake has no offset, trauma decays away, `apply` moves a view by
//! exactly the offset, and a camera shakes through it with the hash and JSON it had before the shake moved out.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Camera, ScreenShake, StateHasher, View};

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

#[test]
fn a_still_shake_has_no_offset() {
    let mut shake = ScreenShake::new(4, Fx::from_int(3), Fx(5_000));
    for tick in 1..=20 {
        shake.tick(tick);
        assert_eq!(shake.offset(), Vec2Fx::ZERO);
    }
    assert_eq!(shake.trauma(), Fx::ZERO);
}

#[test]
fn trauma_decays_to_zero_and_the_shake_stops() {
    let mut shake = ScreenShake::new(9, Fx::from_int(2), Fx(8_000));
    shake.add_trauma(Fx::from_int(5));
    assert_eq!(shake.trauma(), Fx::ONE, "trauma saturates at one");
    let mut moved = false;
    let mut last = shake.trauma();
    for tick in 1..=9 {
        shake.tick(tick);
        moved |= shake.offset() != Vec2Fx::ZERO;
        assert!(shake.trauma() < last, "trauma falls every tick");
        last = shake.trauma();
    }
    assert!(moved, "trauma shakes the view");
    for tick in 10..=12 {
        shake.tick(tick);
    }
    assert_eq!(shake.trauma(), Fx::ZERO);
    shake.tick(13);
    assert_eq!(shake.offset(), Vec2Fx::ZERO);
}

#[test]
fn apply_moves_a_view_by_exactly_the_offset() {
    let mut shake = ScreenShake::new(1, Fx::from_int(4), Fx(2_000));
    shake.add_trauma(Fx::ONE);
    shake.tick(3);
    assert_ne!(shake.offset(), Vec2Fx::ZERO);
    let view = View {
        center: pos(10, -4),
        half_height: Fx::from_int(9),
    };
    let shaken = shake.apply(view);
    assert_eq!(shaken.half_height, view.half_height);
    assert_eq!(shaken.center, view.center.offset(shake.offset()));
}

#[test]
fn a_camera_shakes_the_same_as_a_standalone_shake() {
    let mut camera = Camera::new(pos(0, 0), Fx::from_int(9));
    camera.set_shake(21, Fx::from_int(3), Fx(6_000));
    let mut shake = ScreenShake::new(21, Fx::from_int(3), Fx(6_000));
    camera.add_trauma(Fx(45_000));
    shake.add_trauma(Fx(45_000));
    for tick in 1..=12 {
        camera.tick(tick);
        shake.tick(tick);
        assert_eq!(camera.shake(), &shake);
        assert_eq!(camera.shake().offset(), shake.offset());
        assert_eq!(camera.view().center, pos(0, 0).offset(shake.offset()));
    }
}

#[test]
fn a_shaken_camera_keeps_its_hash_and_json() {
    let mut camera = Camera::new(pos(3, -2), Fx::from_int(9));
    camera.set_follow(Vec2Fx::new(Fx::ONE, Fx::ONE), Fx(20_000));
    camera.follow(pos(8, 1));
    camera.set_shake(11, Fx::from_int(3), Fx(5_000));
    camera.add_trauma(Fx(50_000));
    for tick in 1..=6 {
        camera.tick(tick);
    }
    camera.add_trauma(Fx(30_000));
    for tick in 7..=9 {
        camera.tick(tick);
    }
    let mut h = StateHasher::new();
    camera.hash_into(&mut h);
    // Both computed before the shake moved out of the camera.
    assert_eq!(h.finish().to_hex(), "72d41d0bb71ff384");
    let json = r#"{"center":[448856,-4949],"target":[524288,65536],"deadzone":[65536,65536],"follow_rate":20000,"bounds":null,"keep_height":false,"viewport":[1280,720],"zoom":{"from":589824,"to":589824,"start_tick":0,"duration_ticks":0,"ease":"Linear"},"last_tick":9,"shake_seed":11,"shake_amplitude":196608,"trauma_decay":5000,"trauma":35000,"shake_offset":[44573,-17550]}"#;
    assert_eq!(serde_json::to_string(&camera).unwrap(), json);
    let loaded: Camera = serde_json::from_str(json).unwrap();
    assert_eq!(loaded.view(), camera.view());
    assert_eq!(camera.shake().trauma(), Fx(35_000));
}
