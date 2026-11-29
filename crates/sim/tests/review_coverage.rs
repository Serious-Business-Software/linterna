use fixed::{Fx, WorldPos};
use sim::grid::{Grid, build_grid};
use sim::steer::{neighbors_considered, steer_one};
use sim::{CpuSim, Simulator, Snapshot, Threads, World, load_scenario, run, spawn_world};

const MINIMAL: &str = include_str!("data/minimal.json");

fn world(capacity: u32, edit: impl FnOnce(&mut serde_json::Value)) -> World {
    let mut v: serde_json::Value = serde_json::from_str(MINIMAL).unwrap();
    v["capacity"] = capacity.into();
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

fn count(w: &World, i: usize) -> u32 {
    let mut g = Grid::default();
    build_grid(w, &mut g);
    neighbors_considered(w, &g, i)
}

#[test]
fn restore_resizes_the_spare_buffer() {
    let mut s = sim_of(world(2, |_| {}));
    s.restore(&Snapshot {
        world: world(5, |_| {}),
    });
    s.tick([0, 0]);
    assert_eq!(s.snapshot().world.horde.state.len(), 5);
    s.restore(&Snapshot {
        world: world(1, |_| {}),
    });
    s.tick([0, 0]);
    assert_eq!(s.snapshot().world.horde.state.len(), 1);
}

#[test]
fn separation_push_matches_the_hand_computed_result() {
    let mut w = world(2, |_| {});
    w.horde.set_pos(0, at("100.0", "100.0"));
    w.horde.set_pos(1, at("100.5", "100.0"));
    w.player.pos = at("100.0", "200.0");
    let mut g = Grid::default();
    build_grid(&w, &mut g);
    // seek (0, 2.0) = (0, 131072); push = (-32768, 0); v = desired * 0.25 = (-8192, 32768).
    let (p, v) = steer_one(&w, &g, 0);
    assert_eq!((v.x.0, v.y.0), (-8192, 32768));
    assert_eq!(p.chunk, [0, 0]);
    assert_eq!(
        (p.local[0].0, p.local[1].0),
        (100 * 65536 - 8192, 100 * 65536 + 32768)
    );
}

#[test]
fn a_slot_never_counts_itself() {
    let mut w = world(2, |_| {});
    w.horde.set_pos(0, at("100.0", "100.0"));
    w.horde.set_pos(1, at("100.5", "100.0"));
    assert_eq!((count(&w, 0), count(&w, 1)), (1, 1));
    w.horde.set_pos(1, at("600.0", "600.0"));
    assert_eq!((count(&w, 0), count(&w, 1)), (0, 0));
}

#[test]
fn neighbors_cross_cell_boundaries_and_corners_are_safe() {
    let mut w = world(2, |_| {});
    // Cells are 2 units wide: 1.9 is cell 0, 2.1 is cell 1.
    w.horde.set_pos(0, at("1.9", "1.0"));
    w.horde.set_pos(1, at("2.1", "1.0"));
    assert_eq!((count(&w, 0), count(&w, 1)), (1, 1));
    w.horde.set_pos(0, at("0.0", "0.0"));
    w.horde.set_pos(1, at("0.5", "0.5"));
    assert_eq!((count(&w, 0), count(&w, 1)), (1, 1));
    let max = WorldPos {
        chunk: [0, 0],
        local: [Fx((1 << 26) - 1); 2],
    };
    w.horde.set_pos(0, max);
    w.horde.set_pos(1, at("1023.0", "1023.0"));
    assert_eq!((count(&w, 0), count(&w, 1)), (1, 1));
    let mut g = Grid::default();
    build_grid(&w, &mut g);
    let _ = steer_one(&w, &g, 0);
}

#[test]
fn dead_slots_are_not_neighbors() {
    let mut w = world(2, |_| {});
    w.horde.set_pos(0, at("100.0", "100.0"));
    w.horde.set_pos(1, at("100.5", "100.0"));
    w.horde.state[1] = 0;
    assert_eq!(count(&w, 0), 0);
}

#[test]
fn a_distant_slot_cannot_change_a_result() {
    let mut w = world(3, |_| {});
    w.horde.set_pos(0, at("100.0", "100.0"));
    w.horde.set_pos(1, at("100.5", "100.0"));
    w.horde.set_pos(2, at("700.0", "700.0"));
    let result = |w: &World| {
        let mut g = Grid::default();
        build_grid(w, &mut g);
        steer_one(w, &g, 0)
    };
    let before = result(&w);
    w.horde.set_pos(2, at("300.0", "900.0"));
    w.horde.vel_x[2] = 12345;
    w.horde.health[2] = 1;
    assert_eq!(result(&w), before);
}

#[test]
fn minimal_hash_after_120_ticks_is_pinned() {
    let s = load_scenario(MINIMAL).unwrap();
    let mut sim = CpuSim::new(&s.validate().unwrap(), Threads::Single);
    run(&mut sim, &s, 120);
    assert_eq!(sim.state_hash().to_hex(), "ad350acad8f901fd");
}

#[test]
fn a_horde_inside_the_aura_dies_together_and_respawns_on_time() {
    let mut w = world(8, |v| {
        v["enemy"]["health"] = 1.into();
        v["enemy"]["respawn_delay"] = 50.into();
        v["player"]["contact_damage"] = 3.into();
    });
    w.player.pos = at("512.0", "512.0");
    for i in 0..8 {
        // Slots 0 to 3 sit 3 units away (aura only); 4 to 7 sit 0.5 away and reach the player (contact).
        w.horde
            .set_pos(i, at("512.0", if i < 4 { "515.0" } else { "512.5" }));
    }
    let mut s = sim_of(w);
    s.tick([0, 0]);
    let w1 = s.snapshot().world;
    assert!((0..8).all(|i| !w1.horde.alive(i) && w1.horde.respawn_at[i] == 50));
    assert_eq!(w1.player.damage_taken, 12);
    for _ in 1..50 {
        s.tick([0, 0]);
    }
    let w = s.snapshot().world;
    assert_eq!(w.tick, 50);
    assert!((0..8).all(|i| !w.horde.alive(i)));
    assert_eq!(w.player.damage_taken, 12);
    s.tick([0, 0]);
    let w = s.snapshot().world;
    assert!((0..8).all(|i| w.horde.alive(i) && w.horde.health[i] == 1));
}

#[test]
fn zero_respawn_delay_revives_on_the_next_tick() {
    let mut w = world(1, |v| {
        v["enemy"]["health"] = 1.into();
        v["enemy"]["respawn_delay"] = 0.into();
    });
    w.horde.set_pos(0, at("512.0", "515.0"));
    let mut s = sim_of(w);
    s.tick([0, 0]);
    let w = s.snapshot().world;
    assert!(!w.horde.alive(0));
    assert_eq!(w.horde.respawn_at[0], 0);
    s.tick([0, 0]);
    let w = s.snapshot().world;
    assert!(w.horde.alive(0));
    assert_eq!(w.horde.health[0], 1);
    assert_eq!((w.horde.vel_x[0], w.horde.vel_y[0]), (0, 0));
}
