//! A camera is game state: it saves and loads exactly (so a loaded camera goes on to give the same views), hashes
//! every field that changes what it shows, and says when bounds shrink its half height, or keeps the height and
//! centres the view on any axis the bounds are too small for.

use fixed::{Ease, Fx, Vec2Fx, WorldPos};
use game::{Camera, StateHasher};

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn busy_camera() -> Camera {
    let mut camera = Camera::new(pos(1020, -5), Fx::from_int(9));
    camera.set_follow(Vec2Fx::new(Fx::ONE, Fx::ONE), Fx(20_000));
    camera.set_bounds(Some([pos(-50, -50), pos(1100, 50)]));
    camera.set_viewport([800, 600]);
    camera.set_shake(7, Fx::from_int(2), Fx(4_000));
    camera.set_zoom(Fx::from_int(12), 30, Ease::OutBack);
    camera.add_trauma(Fx(40_000));
    camera.follow(pos(1040, 10));
    for tick in 1..=10 {
        camera.tick(tick);
    }
    camera
}

fn hash(camera: &Camera) -> String {
    let mut h = StateHasher::new();
    camera.hash_into(&mut h);
    h.finish().to_hex()
}

#[test]
fn a_saved_camera_loads_and_carries_on_the_same() {
    let mut camera = busy_camera();
    let json = serde_json::to_string(&camera).unwrap();
    let mut loaded: Camera = serde_json::from_str(&json).unwrap();
    assert_eq!(loaded.view(), camera.view());
    assert_eq!(hash(&loaded), hash(&camera));
    assert_eq!(serde_json::to_string(&loaded).unwrap(), json);
    for tick in 11..=60 {
        camera.tick(tick);
        loaded.tick(tick);
        assert_eq!(loaded.view(), camera.view(), "tick {tick}");
    }
    assert_eq!(hash(&loaded), hash(&camera));
}

#[test]
fn the_hash_follows_what_the_camera_will_show() {
    let camera = busy_camera();
    assert_eq!(hash(&camera), hash(&busy_camera()));
    let mut shaken = busy_camera();
    shaken.add_trauma(Fx::ONE);
    assert_ne!(hash(&shaken), hash(&camera));
    let mut moved = busy_camera();
    moved.follow(pos(0, 0));
    assert_ne!(hash(&moved), hash(&camera));
    let mut fitted = busy_camera();
    fitted.set_keep_half_height(true);
    assert_ne!(hash(&fitted), hash(&camera));
}

#[test]
fn narrow_bounds_shrink_the_half_height_and_say_so() {
    let mut camera = Camera::new(pos(0, 0), Fx::from_int(10));
    camera.set_bounds(Some([pos(-8, -20), pos(8, 20)]));
    assert_eq!(camera.requested_half_height(), Fx::from_int(10));
    assert!(camera.view().half_height < Fx::from_int(10));
    assert!(!camera.keeps_half_height());
}

#[test]
fn keeping_the_half_height_centres_the_view_on_the_narrow_axis() {
    let mut camera = Camera::new(pos(3, 2), Fx::from_int(10));
    camera.set_bounds(Some([pos(-8, -20), pos(8, 20)]));
    camera.set_keep_half_height(true);
    assert!(camera.keeps_half_height());
    camera.tick(0);
    let view = camera.view();
    assert_eq!(view.half_height, Fx::from_int(10));
    // Too narrow for the 16:9 width, so x centres on the bounds; 40 tall is room for 20, so y still clamps.
    assert_eq!(view.center, pos(0, 2));
    camera.set_follow(Vec2Fx::ZERO, Fx::ONE);
    camera.follow(pos(5, 30));
    camera.tick(1);
    assert_eq!(camera.view().center, pos(0, 10));
}
