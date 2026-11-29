use fixed::{Fx, WorldPos};
use sim::grid::{Grid, build_grid};
use sim::steer::neighbors_considered;
use sim::{CpuSim, Simulator, Snapshot, Threads, World, load_scenario, spawn_world};

fn world(capacity: u32, edit: impl FnOnce(&mut serde_json::Value)) -> World {
    let mut v: serde_json::Value = serde_json::from_str(include_str!("data/minimal.json")).unwrap();
    v["capacity"] = capacity.into();
    edit(&mut v);
    spawn_world(&load_scenario(&v.to_string()).unwrap().validate().unwrap())
}

fn at(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn sim_of(w: World) -> CpuSim {
    let mut s = CpuSim::new(&w.params, Threads::Single);
    s.restore(&Snapshot { world: w });
    s
}

fn speed(w: &World, i: usize) -> u32 {
    fixed::Vec2Fx::new(Fx(w.horde.vel_x[i]), Fx(w.horde.vel_y[i])).length_raw()
}

#[test]
fn an_enemy_accelerates_toward_the_player() {
    let mut w = world(1, |_| {});
    w.horde.set_pos(0, at(100, 100));
    w.player.pos = at(110, 100);
    let mut s = sim_of(w);
    s.tick([0, 0]);
    let w = s.snapshot().world;
    assert!(w.horde.vel_x[0] > 0);
    assert_eq!(w.horde.vel_y[0], 0);
}

#[test]
fn speed_never_exceeds_the_maximum() {
    let mut s = sim_of(world(50, |_| {}));
    let max = s.snapshot().world.params.enemy.max_speed.0 as u32;
    for t in 0..1000 {
        s.tick([[1, 0], [0, 1], [-1, -1]][t / 40 % 3]);
        let w = s.snapshot().world;
        for i in 0..50 {
            assert!(speed(&w, i) <= max, "tick {t} slot {i}");
        }
    }
}

#[test]
fn a_clump_considers_at_most_the_cap_and_is_repeatable() {
    let clump = || {
        let mut w = world(200, |v| v["enemy"]["max_neighbors"] = 16.into());
        for i in 0..200 {
            w.horde.set_pos(i, at(300, 300));
        }
        w
    };
    let w = clump();
    let mut g = Grid::default();
    build_grid(&w, &mut g);
    for i in 0..200 {
        assert_eq!(neighbors_considered(&w, &g, i), 16);
    }
    let run = || {
        let mut s = sim_of(clump());
        (0..20).map(|_| s.tick([1, 0])).collect::<Vec<_>>()
    };
    assert_eq!(run(), run());
}

#[test]
fn enemies_stay_inside_the_arena_edges() {
    let mut w = world(2, |_| {});
    let edge = (1 << 26) - 1;
    w.horde.set_pos(
        0,
        WorldPos {
            chunk: [0, 0],
            local: [Fx(edge), Fx(5)],
        },
    );
    w.horde.vel_x[0] = Fx::from_int(2).0;
    w.horde.set_pos(
        1,
        WorldPos {
            chunk: [0, 0],
            local: [Fx(5), Fx(0)],
        },
    );
    w.horde.vel_y[1] = Fx::from_int(-2).0;
    w.player.pos = at(500, 500);
    let mut s = sim_of(w);
    s.tick([0, 0]);
    let w = s.snapshot().world;
    assert_eq!(w.horde.pos(0).local[0], Fx(edge));
    assert_eq!(w.horde.pos(1).local[1], Fx(0));
    assert!(w.params.contains(w.horde.pos(0)) && w.params.contains(w.horde.pos(1)));
}
