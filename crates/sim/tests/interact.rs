use fixed::{Fx, WorldPos};
use sim::{CpuSim, Simulator, Snapshot, Threads, World, load_scenario, spawn_world};

fn world(edit: impl FnOnce(&mut serde_json::Value)) -> World {
    let mut v: serde_json::Value = serde_json::from_str(include_str!("data/minimal.json")).unwrap();
    edit(&mut v);
    spawn_world(&load_scenario(&v.to_string()).unwrap().validate().unwrap())
}

fn at(x: &str, y: &str) -> WorldPos {
    WorldPos::from_units(Fx::parse(x).unwrap(), Fx::parse(y).unwrap())
}

fn sim_of(w: World) -> CpuSim {
    let mut s = CpuSim::new(&w.params, Threads::Single);
    s.restore(&Snapshot { world: w });
    s
}

#[test]
fn the_aura_kills_and_the_enemy_respawns_after_the_delay() {
    let mut w = world(|v| {
        v["capacity"] = 1.into();
        v["enemy"]["health"] = 3.into();
        v["enemy"]["respawn_delay"] = 5.into();
        v["player"]["contact_damage"] = 0.into();
    });
    w.horde.set_pos(0, at("512.0", "515.5"));
    let mut s = sim_of(w);
    let state = |s: &CpuSim| {
        let w = s.snapshot().world;
        (w.horde.alive(0), w.horde.health[0], w.horde.respawn_at[0])
    };
    s.tick([0, 0]);
    s.tick([0, 0]);
    assert_eq!(state(&s), (true, 1, 0));
    s.tick([0, 0]);
    assert_eq!(state(&s), (false, 0, 2 + 5));
    for _ in 0..4 {
        s.tick([0, 0]);
        assert!(!state(&s).0);
    }
    s.tick([0, 0]);
    let w = s.snapshot().world;
    assert_eq!(w.tick, 8);
    assert!(w.horde.alive(0));
    assert_eq!(w.horde.health[0], 3);
    assert_eq!((w.horde.vel_x[0], w.horde.vel_y[0]), (0, 0));
}

#[test]
fn contact_damages_the_player_every_tick() {
    let mut w = world(|v| {
        v["capacity"] = 1.into();
        v["enemy"]["health"] = 1000.into();
        v["player"]["aura_damage"] = 0.into();
        v["player"]["contact_damage"] = 7.into();
    });
    w.horde.set_pos(0, at("512.0", "512.5"));
    let mut s = sim_of(w);
    for t in 1..=3 {
        s.tick([0, 0]);
        assert_eq!(s.snapshot().world.player.damage_taken, 7 * t);
    }
}

#[test]
fn capacity_one_runs_500_ticks() {
    let w = world(|v| v["capacity"] = 1.into());
    let run = || {
        let mut s = sim_of(w.clone());
        (0..500).map(|_| s.tick([1, 0])).last().unwrap()
    };
    assert_eq!(run(), run());
}

#[test]
fn everyone_dead_at_once_is_stable() {
    let make = || {
        world(|v| {
            v["capacity"] = 64.into();
            v["spawn"] = serde_json::json!({"kind": "near_player", "radius": "2.0"});
            v["enemy"]["health"] = 1.into();
            v["enemy"]["respawn_delay"] = 1000.into();
        })
    };
    let run = || {
        let mut s = sim_of(make());
        let mut hashes = Vec::new();
        for t in 0..500 {
            hashes.push(s.tick([0, 1]));
            if t >= 2 {
                let w = s.snapshot().world;
                assert!((0..64).all(|i| !w.horde.alive(i)), "tick {t}");
            }
        }
        hashes
    };
    assert_eq!(run(), run());
}
