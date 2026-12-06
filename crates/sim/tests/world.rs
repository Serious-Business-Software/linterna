use fixed::{Fx, WorldPos};
use sim::world::STATE_ALIVE;
use sim::{Resolved, load_scenario, move_player, spawn_world};

fn resolved(edit: impl FnOnce(&mut serde_json::Value)) -> Resolved {
    let mut v: serde_json::Value = serde_json::from_str(include_str!("data/minimal.json")).unwrap();
    edit(&mut v);
    load_scenario(&v.to_string()).unwrap().validate().unwrap()
}

#[test]
fn spawning_is_deterministic_and_seeded() {
    let a = spawn_world(&resolved(|_| {}));
    let b = spawn_world(&resolved(|_| {}));
    assert_eq!(a.hash(), b.hash());
    let c = spawn_world(&resolved(|v| v["seed"] = 2.into()));
    assert_ne!(a.hash(), c.hash());
}

#[test]
fn enemies_spawn_inside_the_arena_alive_with_full_health() {
    for edit in [
        |_: &mut serde_json::Value| {},
        |v: &mut serde_json::Value| {
            v["arena"]["size_chunks"] = serde_json::json!([3, 2]);
            v["arena"]["origin_chunk"] = serde_json::json!([-1, 5]);
            v["player"]["start"] = serde_json::json!(["0.0", "0.0"]);
            v["capacity"] = 200.into();
        },
        |v: &mut serde_json::Value| {
            v["spawn"] = serde_json::json!({"kind": "near_player", "radius": "40.0"});
            v["player"]["start"] = serde_json::json!(["10.0", "1.0"]);
            v["capacity"] = 200.into();
        },
    ] {
        let r = resolved(edit);
        let w = spawn_world(&r);
        assert_eq!(w.horde.health.len(), r.capacity as usize);
        for i in 0..r.capacity as usize {
            assert!(r.contains(w.horde.pos(i)), "enemy {i} outside the arena");
            assert!(w.horde.alive(i));
            assert_eq!(w.horde.state[i], STATE_ALIVE);
            assert_eq!(w.horde.health[i], r.enemy.health);
            assert_eq!(
                (w.horde.vel_x[i], w.horde.vel_y[i], w.horde.respawn_at[i]),
                (0, 0, 0)
            );
        }
    }
}

#[test]
fn diagonal_movement_is_scaled() {
    let r = resolved(|_| {});
    let mut w = spawn_world(&r);
    let start = w.player.pos;
    move_player(&mut w, [1, 1]);
    let step = ((r.player.speed.0 as i64 * 46341) >> 16) as i32;
    assert_eq!(w.player.pos.local[0].0, start.local[0].0 + step);
    assert_eq!(w.player.pos.local[1].0, start.local[1].0 + step);
    move_player(&mut w, [-1, 0]);
    assert_eq!(
        w.player.pos.local[0].0,
        start.local[0].0 + step - r.player.speed.0
    );
}

#[test]
fn movement_clamps_at_the_arena_edge() {
    let r = resolved(|v| v["player"]["start"] = serde_json::json!(["1023.99", "0.0"]));
    let mut w = spawn_world(&r);
    for _ in 0..100 {
        move_player(&mut w, [1, -1]);
    }
    assert!(r.contains(w.player.pos));
    assert_eq!(w.player.pos.chunk, [0, 0]);
    assert_eq!(w.player.pos.local[0], Fx((1 << 26) - 1));
    assert_eq!(w.player.pos.local[1], Fx(0));
    assert_eq!(
        w.player.pos,
        WorldPos {
            chunk: [0, 0],
            local: [Fx((1 << 26) - 1), Fx(0)]
        }
    );
}
