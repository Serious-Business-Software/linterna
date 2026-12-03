use fixed::{Ease, Fx, Vec2Fx, WorldPos};
use game::Camera;

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

#[test]
fn following_stays_still_inside_the_deadzone() {
    let mut camera = Camera::new(pos(10, 10), Fx::from_int(9));
    camera.set_follow(Vec2Fx::new(Fx::from_int(3), Fx::from_int(2)), Fx::ONE);
    camera.follow(pos(13, 8));
    camera.tick(1);
    assert_eq!(camera.view().center, pos(10, 10));
    camera.follow(pos(14, 11));
    camera.tick(2);
    assert_eq!(camera.view().center, pos(11, 10));
}

#[test]
fn following_converges_in_both_directions_across_chunks() {
    let mut camera = Camera::new(pos(1020, -1020), Fx::from_int(9));
    camera.set_follow(Vec2Fx::ZERO, Fx(32_768));
    let target = pos(1028, -1028);
    camera.follow(target);
    camera.tick(1);
    assert_eq!(camera.view().center, pos(1024, -1024));
    for tick in 2..=32 {
        camera.tick(tick);
    }
    assert_eq!(camera.view().center, target);
}

#[test]
fn bounds_clamp_the_view_edges_even_with_shake() {
    let mut camera = Camera::new(pos(0, 0), Fx::from_int(9));
    camera.set_bounds(Some([pos(-80, -30), pos(80, 30)]));
    camera.set_follow(Vec2Fx::ZERO, Fx::ONE);
    camera.follow(pos(200, -200));
    camera.tick(0);
    assert_eq!(camera.view().center, pos(64, -21));

    camera.add_trauma(Fx::ONE);
    for tick in 1..=20 {
        camera.tick(tick);
        let center = pos(0, 0).delta_to(camera.view().center);
        assert!((Fx::from_int(-64)..=Fx::from_int(64)).contains(&center.x));
        assert!((Fx::from_int(-21)..=Fx::from_int(21)).contains(&center.y));
    }
}

#[test]
fn zoom_fits_bounds_at_the_configured_viewport_aspect() {
    let mut camera = Camera::new(pos(12, 4), Fx::from_int(40));
    camera.set_bounds(Some([pos(-20, -16), pos(20, 16)]));
    camera.set_viewport([300, 300]);
    assert_eq!(camera.view().half_height, Fx::from_int(9));
    assert_eq!(camera.view().center, pos(4, 0));

    camera.set_viewport([300, 100]);
    let view = camera.view();
    assert_eq!(view.half_height, Fx(436_906));
    assert_eq!(view.center, WorldPos::from_units(Fx(2), Fx::from_int(4)));

    camera.set_bounds(None);
    assert_eq!(camera.view().half_height, Fx::from_int(40));
}

#[test]
fn bounds_can_be_far_from_the_origin() {
    let min = WorldPos {
        chunk: [100_000, -100_000],
        local: [Fx::ZERO; 2],
    };
    let max = min.offset(Vec2Fx::new(Fx::from_int(60), Fx::from_int(50)));
    let mut camera = Camera::new(pos(0, 0), Fx::from_int(9));
    camera.set_bounds(Some([min, max]));
    assert_eq!(
        camera.view().center,
        min.offset(Vec2Fx::new(Fx::from_int(16), Fx::from_int(41)))
    );
    camera.tick(1);
    camera.set_follow(Vec2Fx::ZERO, Fx::ONE);
    camera.follow(min.offset(Vec2Fx::new(Fx::from_int(30), Fx::from_int(25))));
    camera.tick(2);
    assert_eq!(
        camera.view().center,
        min.offset(Vec2Fx::new(Fx::from_int(30), Fx::from_int(25)))
    );
}

#[test]
fn seeded_shake_replays_and_decays_to_exactly_zero() {
    let center = pos(10, -10);
    let mut a = Camera::new(center, Fx::from_int(9));
    let mut b = Camera::new(center, Fx::from_int(9));
    for camera in [&mut a, &mut b] {
        camera.set_shake(42, Fx::from_int(4), Fx(16_384));
        camera.add_trauma(Fx::ONE);
    }
    let mut shaken = false;
    for tick in 0..8 {
        a.tick(tick);
        b.tick(tick);
        assert_eq!(a.view(), b.view(), "tick {tick}");
        if tick < 4 {
            shaken |= a.view().center != center;
        } else {
            assert_eq!(a.view().center, center);
        }
    }
    assert!(shaken);
}

#[test]
fn zoom_samples_the_tick_clock_and_can_be_retargeted() {
    let mut camera = Camera::new(pos(0, 0), Fx::from_int(4));
    camera.tick(10);
    camera.set_zoom(Fx::from_int(12), 4, Ease::InQuad);
    assert_eq!(camera.view().half_height, Fx::from_int(4));
    camera.tick(12);
    assert_eq!(camera.view().half_height, Fx::from_int(6));
    camera.set_zoom(Fx::from_int(10), 2, Ease::Linear);
    camera.tick(13);
    assert_eq!(camera.view().half_height, Fx::from_int(8));
    camera.tick(14);
    assert_eq!(camera.view().half_height, Fx::from_int(10));
    camera.set_zoom(Fx::from_int(3), 0, Ease::OutBack);
    assert_eq!(camera.view().half_height, Fx::from_int(3));
}
