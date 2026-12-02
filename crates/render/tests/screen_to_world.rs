//! Camera::screen_to_world converts physical screen pixels to deterministic world positions.

use fixed::{Fx, Vec2Fx, WorldPos};
use render::present::{Camera, relative_units};

#[test]
fn screen_to_world_maps_center_and_corners() {
    let camera = Camera {
        center: WorldPos::from_units(Fx::from_int(10), Fx::from_int(-5)),
        half_extent_units: [16.0, 9.0],
    };
    let size = [1280, 720];

    let center = camera.screen_to_world([640.0, 360.0], size).unwrap();
    assert_eq!(center, camera.center);

    let top_right = camera.screen_to_world([1280.0, 0.0], size).unwrap();
    assert_eq!(
        top_right,
        camera
            .center
            .offset(Vec2Fx::new(Fx::from_int(16), Fx::from_int(9)))
    );

    let bottom_left = camera.screen_to_world([0.0, 720.0], size).unwrap();
    assert_eq!(
        bottom_left,
        camera
            .center
            .offset(Vec2Fx::new(Fx::from_int(-16), Fx::from_int(-9)))
    );

    let sample = camera.screen_to_world([960.0, 180.0], size).unwrap();
    let rel = relative_units(sample, camera.center);
    let tol = 1.0 / 65536.0;
    assert!((rel[0] - 8.0).abs() <= tol, "{rel:?}");
    assert!((rel[1] - 4.5).abs() <= tol, "{rel:?}");
}

#[test]
fn screen_to_world_crosses_chunk_boundaries() {
    let camera = Camera {
        center: WorldPos {
            chunk: [0, 0],
            local: [Fx(32768), Fx(32768)],
        },
        half_extent_units: [16.0, 9.0],
    };
    let left_mid = camera.screen_to_world([0.0, 360.0], [1280, 720]).unwrap();
    assert_eq!(left_mid.chunk, [-1, 0]);
    assert_eq!(left_mid.local[0], Fx(1024 * 65536 - 15 * 65536 - 32768));
}

#[test]
fn screen_to_world_rejects_zero_viewport_or_non_finite() {
    let camera = Camera {
        center: WorldPos::default(),
        half_extent_units: [16.0, 9.0],
    };
    assert_eq!(camera.screen_to_world([100.0, 100.0], [0, 720]), None);
    assert_eq!(camera.screen_to_world([100.0, 100.0], [1280, 0]), None);
    assert_eq!(camera.screen_to_world([f32::NAN, 0.0], [1280, 720]), None);
    assert_eq!(
        camera.screen_to_world([f32::INFINITY, 0.0], [1280, 720]),
        None
    );
}
