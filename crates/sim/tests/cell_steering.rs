use fixed::{Fx, Vec2Fx, WorldPos, rand};
use sim::cpu::with_thread_count;
use sim::grid::{Grid, build_grid};
use sim::steer::{CellSteering, integrate};
use sim::{World, load_scenario, move_player, spawn_world};

fn world(capacity: u32, seed: u32) -> World {
    let mut json: serde_json::Value =
        serde_json::from_str(include_str!("data/minimal.json")).unwrap();
    json["capacity"] = capacity.into();
    json["seed"] = seed.into();
    spawn_world(
        &load_scenario(&json.to_string())
            .unwrap()
            .validate()
            .unwrap(),
    )
}

fn compare_ticks(mut world: World, seed: u32, caps: &[u32]) {
    with_thread_count(4, || {
        let mut steering = CellSteering::default();
        let mut grid = Grid::default();
        let mut expected = world.horde.clone();
        let mut actual = expected.clone();
        for &cap in caps {
            world.params.enemy.max_neighbors = cap;
            for tick in 0..6 {
                move_player(&mut world, [[1, 0], [0, -1], [-1, 1]][tick % 3]);
                build_grid(&world, &mut grid);
                integrate(&world, &grid, &mut expected);
                for parallel in [false, true] {
                    steering.integrate(&world, &mut actual, parallel);
                    assert_eq!(
                        actual, expected,
                        "seed {seed}, cap {cap}, tick {tick}, parallel {parallel}"
                    );
                }
                std::mem::swap(&mut world.horde, &mut expected);
                world.tick += 1;
            }
        }
    });
}

#[test]
fn shared_candidates_match_per_entity_steering_in_random_worlds() {
    for seed in [17, 82, 101] {
        let mut world = world(577, seed);
        let center = world.player.pos;
        for i in 0..world.horde.state.len() {
            let sample = |stream| rand(seed, 0, i as u32, stream);
            let offset = |stream| Fx((sample(stream) % (12 << 16)) as i32 - (6 << 16));
            if i % 4 != 0 {
                world
                    .horde
                    .set_pos(i, center.offset(Vec2Fx::new(offset(0), offset(1))));
            }
            world.horde.vel_x[i] = offset(2).0;
            world.horde.vel_y[i] = offset(3).0;
            if sample(4) % 7 == 0 {
                world.horde.state[i] = 0;
                world.horde.respawn_at[i] = sample(5) % 7;
            }
        }
        compare_ticks(world, seed, &[0, 1, 7, 64]);
    }
}

#[test]
fn shared_candidates_match_per_entity_steering_in_a_clump_at_the_arena_edge() {
    let mut world = world(3_375, 21);
    world.player.pos = WorldPos::from_units(Fx::from_int(3), Fx::from_int(3));
    for i in 0..world.horde.state.len() {
        let pos = if i < 3_300 {
            // Most slots begin in cell (0, 0). Three neighboring cells straddle its edges.
            let base_x = if i < 3_200 || i % 2 == 0 { 1 } else { 2 };
            let base_y = if i < 3_200 || i % 3 == 0 { 1 } else { 2 };
            let offset = |base, stream| {
                let raw = (rand(21, 0, i as u32, stream) % (1 << 15)) as i32;
                Fx(Fx::from_int(base).0 + raw)
            };
            WorldPos::from_units(offset(base_x, 0), offset(base_y, 1))
        } else {
            // Three entities per isolated cell farther along the y = 0 edge.
            let index = i as i32 - 3_300;
            let cell_x = Fx::from_int(60 + index / 3 * 8);
            WorldPos::from_units(Fx(cell_x.0 + index % 3 * (1 << 14)), Fx::ZERO)
        };
        world.horde.set_pos(i, pos);
    }
    compare_ticks(world, 21, &[16, 1, 64]);
}
