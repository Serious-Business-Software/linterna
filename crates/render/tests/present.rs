use fixed::{Fx, WorldPos};
use render::instance::SpriteInstance;
use render::present::{Camera, lerp2, relative_units};
use sim::scenario::{Arena, Resolved};

fn arena_resolved(size: [u32; 2], origin: [i32; 2]) -> Resolved {
    let mut s = sim::load_scenario(include_str!("../../../scenarios/swarm-100k.json")).unwrap();
    s.arena = Arena {
        origin_chunk: origin,
        size_chunks: size,
    };
    s.validate().unwrap()
}

fn pos(chunk: [i32; 2], x: f64, y: f64) -> WorldPos {
    WorldPos {
        chunk,
        local: [Fx((x * 65536.0) as i32), Fx((y * 65536.0) as i32)],
    }
}

#[test]
fn instance_is_sixteen_bytes_and_round_trips() {
    assert_eq!(std::mem::size_of::<SpriteInstance>(), 16);
    let i = SpriteInstance::new([1.0, 2.0], 3, 4, 5, 16);
    assert_eq!(i.pos, [1.0, 2.0]);
    assert_eq!(
        (i.sprite(), i.frame(), i.tint(), i.scale_q4()),
        (3, 4, 5, 16)
    );
    assert_eq!(i.extra, 0);
}

#[test]
fn relative_units_crosses_negative_chunks_without_a_jump() {
    let p = pos([-1, 0], 1023.5, 0.0);
    let o = pos([0, 0], 0.5, 0.0);
    assert_eq!(relative_units(p, o), [-1.0, 0.0]);
    let on_boundary = pos([0, 0], 0.0, 0.0);
    let just_below = pos([-1, 0], 1023.5, 0.0);
    assert_eq!(relative_units(just_below, on_boundary), [-0.5, 0.0]);
}

#[test]
fn lerp2_interpolates() {
    assert_eq!(lerp2([0.0, 0.0], [2.0, 4.0], 0.25), [0.5, 1.0]);
}

#[test]
fn fit_arena_contains_every_corner() {
    let r = arena_resolved([2, 2], [-1, -1]);
    let cam = Camera::fit_arena(&r, 1.5);
    for (cx, cy) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] {
        let corner = pos([cx, cy], 0.0, 0.0);
        assert!(cam.contains(relative_units(corner, cam.center), 0.0));
    }
}

#[test]
fn follow_contains_by_half_extent() {
    let p = pos([0, 0], 100.0, 100.0);
    let cam = Camera::follow(p, 32.0, 1.5);
    assert!(cam.contains([47.0, 0.0], 0.0));
    assert!(!cam.contains([49.0, 0.0], 0.0));
    assert!(cam.contains([49.0, 0.0], 2.0));
}
