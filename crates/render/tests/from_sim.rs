use fixed::{Fx, WorldPos};
use render::from_sim::build_instances;
use render::instance::SpriteInstance;
use render::present::{Camera, relative_units};
use sim::scenario::{Arena, Resolved};
use sim::{World, spawn_world};

fn pos(chunk: [i32; 2], x: f64, y: f64) -> WorldPos {
    WorldPos {
        chunk,
        local: [Fx((x * 65536.0) as i32), Fx((y * 65536.0) as i32)],
    }
}

fn resolved(capacity: u32, size: [u32; 2], origin: [i32; 2]) -> Resolved {
    let mut s = sim::load_scenario(include_str!("../../../scenarios/swarm-100k.json")).unwrap();
    s.capacity = capacity;
    s.arena = Arena {
        origin_chunk: origin,
        size_chunks: size,
    };
    s.validate().unwrap()
}

/// Three slots at (10,10), (20,10), (30,10) in chunk 0, slot 1 dead, player at (5,5).
fn world() -> World {
    let mut w = spawn_world(&resolved(3, [1, 1], [0, 0]));
    for i in 0..3 {
        w.horde
            .set_pos(i, pos([0, 0], 10.0 + 10.0 * i as f64, 10.0));
    }
    w.horde.state[1] = 0;
    w.player.pos = pos([0, 0], 5.0, 5.0);
    w
}

fn camera_at(center: WorldPos, half: f32) -> Camera {
    Camera {
        center,
        half_extent_units: [half, half],
    }
}

fn build(prev: &World, curr: &World, t: f32, cam: &Camera) -> Vec<SpriteInstance> {
    let mut out = Vec::new();
    build_instances(prev, curr, t, cam, &mut out);
    out
}

#[test]
fn two_enemies_and_the_player_last() {
    let w = world();
    let cam = camera_at(pos([0, 0], 0.0, 0.0), 100.0);
    let out = build(&w, &w, 0.5, &cam);
    assert_eq!(out.len(), 3);
    assert_eq!(out[0].pos, [10.0, 10.0]);
    assert_eq!(out[1].pos, [30.0, 10.0]);
    assert_eq!(
        (out[0].sprite(), out[1].sprite(), out[2].sprite()),
        (0, 0, 1)
    );
    assert_eq!(out[2].pos, [5.0, 5.0]);
    assert_eq!(out[0].scale_q4(), 8);
    assert_eq!(out[2].scale_q4(), 16);
}

#[test]
fn t_zero_and_one_give_prev_and_curr_positions() {
    let prev = world();
    let mut curr = world();
    curr.tick = 1;
    curr.horde.set_pos(0, pos([0, 0], 14.0, 12.0));
    curr.player.pos = pos([0, 0], 9.0, 5.0);
    let cam = camera_at(pos([0, 0], 0.0, 0.0), 100.0);
    let a = build(&prev, &curr, 0.0, &cam);
    assert_eq!((a[0].pos, a[2].pos), ([10.0, 10.0], [5.0, 5.0]));
    let b = build(&prev, &curr, 1.0, &cam);
    assert_eq!((b[0].pos, b[2].pos), ([14.0, 12.0], [9.0, 5.0]));
    let m = build(&prev, &curr, 0.5, &cam);
    assert_eq!(m[0].pos, [12.0, 11.0]);
}

#[test]
fn a_slot_that_respawned_uses_the_current_position() {
    let mut prev = world();
    prev.horde.state[0] = 0;
    prev.horde.set_pos(0, pos([0, 0], 90.0, 90.0));
    let curr = world();
    let cam = camera_at(pos([0, 0], 0.0, 0.0), 100.0);
    let out = build(&prev, &curr, 0.0, &cam);
    assert_eq!(out[0].pos, [10.0, 10.0]);
}

#[test]
fn enemies_outside_a_follow_camera_are_culled() {
    let w = world();
    let cam = Camera::follow(w.player.pos, 12.0, 1.0);
    let out = build(&w, &w, 0.0, &cam);
    assert_eq!(out.len(), 2, "slot 0 near, slot 2 at x=30 far");
    assert_eq!((out[0].pos, out[1].pos), ([5.0, 5.0], [0.0, 0.0]));
}

#[test]
fn frame_follows_tick_and_slot() {
    let mut curr = world();
    curr.tick = 17;
    let cam = camera_at(pos([0, 0], 0.0, 0.0), 100.0);
    let out = build(&curr, &curr, 0.0, &cam);
    assert_eq!(out[0].frame(), 2);
    assert_eq!(out[1].frame(), 0, "slot 2: (17 / 8 + 2) % 4");
}

#[test]
fn output_is_identical_across_calls_and_thread_pools() {
    let mut w = spawn_world(&resolved(20_000, [1, 1], [0, 0]));
    w.tick = 40;
    let cam = camera_at(w.player.pos, 400.0);
    let reference = build(&w, &w, 0.25, &cam);
    assert!(reference.len() > 1000);
    assert_eq!(reference, build(&w, &w, 0.25, &cam));
    for threads in [1, 8] {
        let mut got = Vec::new();
        sim::cpu::with_thread_count(threads, || got = build(&w, &w, 0.25, &cam));
        assert_eq!(reference, got, "{threads} threads");
    }
}

#[test]
fn out_is_cleared_and_reused() {
    let w = world();
    let cam = camera_at(pos([0, 0], 0.0, 0.0), 100.0);
    let mut out = vec![SpriteInstance::new([9.0; 2], 0, 0, 0, 1); 10];
    build_instances(&w, &w, 0.0, &cam, &mut out);
    assert_eq!(out.len(), 3);
}

#[test]
fn relative_units_table() {
    let z = |x: f64| Fx((x * 65536.0) as i32);
    // (point, origin, expected raw Fx per axis before dividing by 65536)
    let cases: [(WorldPos, WorldPos, [i64; 2]); 5] = [
        (pos([0, 0], 3.0, 0.0), pos([0, 0], 1.0, 0.0), [2 << 16, 0]),
        (
            pos([0, 0], 0.0, 7.0),
            pos([0, 0], 0.0, 2.5),
            [0, (4.5 * 65536.0) as i64],
        ),
        (
            pos([-3, 5], 4.0, 1.0),
            pos([-2, 5], 0.0, 0.5),
            [-(1024 << 16) + (4 << 16), (0.5 * 65536.0) as i64],
        ),
        (
            pos([-1, 0], 0.0, 0.0),
            pos([0, 0], 0.0, 0.0),
            [-(1024 << 16), 0],
        ),
        (
            WorldPos {
                chunk: [12, -12],
                local: [Fx(65600), z(0.0)],
            },
            WorldPos::default(),
            [(12 << 26) + 65600, -(12 << 26)],
        ),
    ];
    for (p, o, raw) in cases {
        let got = relative_units(p, o);
        let want = [
            raw[0] as i32 as f32 / 65536.0,
            raw[1] as i32 as f32 / 65536.0,
        ];
        assert_eq!(got, want, "{p:?} vs {o:?}");
    }
    assert_eq!(
        relative_units(pos([-1, 0], 0.0, 0.0), pos([0, 0], 0.0, 0.0))[0],
        -1024.0
    );
    assert_eq!(
        relative_units(
            WorldPos {
                chunk: [12, 0],
                local: [Fx(65600), Fx(0)]
            },
            WorldPos::default()
        )[0],
        12_289.001
    );
}

#[test]
fn fit_arena_contains_the_corners_of_an_odd_three_by_one_arena() {
    let r = resolved(1, [3, 1], [-1, 0]);
    let cam = Camera::fit_arena(&r, 16.0 / 9.0);
    for corner in [r.arena_min(), r.arena_max()] {
        assert!(cam.contains(relative_units(corner, cam.center), 0.0));
    }
    let lo = r.arena_min();
    let hi = r.arena_max();
    for p in [
        WorldPos {
            chunk: [lo.chunk[0], hi.chunk[1]],
            ..lo
        },
        WorldPos {
            chunk: [hi.chunk[0], lo.chunk[1]],
            ..lo
        },
    ] {
        assert!(cam.contains(relative_units(p, cam.center), 0.0));
    }
}
