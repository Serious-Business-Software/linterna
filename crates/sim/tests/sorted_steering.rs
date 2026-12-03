use fixed::{Fx, Vec2Fx, WorldPos, rand};
use sim::cpu::with_thread_count;
use sim::grid::{Grid, build_grid};
use sim::interact::interact_one;
use sim::steer::{SortedSteering, integrate};
use sim::{CpuSim, Simulator, Snapshot, Threads, World, load_scenario, move_player, spawn_world};

fn world(capacity: u32) -> World {
    let mut json: serde_json::Value =
        serde_json::from_str(include_str!("data/minimal.json")).unwrap();
    json["capacity"] = capacity.into();
    json["arena"]["size_chunks"] = serde_json::json!([2, 1]);
    spawn_world(
        &load_scenario(&json.to_string())
            .unwrap()
            .validate()
            .unwrap(),
    )
}

fn advance(w: &mut World) {
    let mut next = w.horde.clone();
    for i in 0..next.state.len() {
        let damage = interact_one(w, &mut next, i);
        w.player.damage_taken = w.player.damage_taken.wrapping_add(damage);
    }
    w.horde = next;
    w.tick += 1;
}

#[test]
fn sorted_steering_matches_slot_order_across_ticks() {
    with_thread_count(4, || {
        let mut sorted = SortedSteering::default();
        let mut grid = Grid::default();
        for (seed, cap) in [(17, 0), (82, 3), (101, 16)] {
            let mut reference = world(if cap == 3 { 321 } else { 193 });
            reference.params.enemy.max_neighbors = cap;
            // Place a dense randomized cloud across a chunk boundary, and leave some slots far away.
            let center = WorldPos::from_units(Fx::from_int(1024), Fx::from_int(512));
            reference.player.pos = center;
            for i in 0..reference.horde.state.len() {
                let sample = |stream| rand(seed, 0, i as u32, stream);
                if i % 5 != 0 {
                    let offset = |stream| Fx((sample(stream) % (8 << 16)) as i32 - (4 << 16));
                    reference
                        .horde
                        .set_pos(i, center.offset(Vec2Fx::new(offset(0), offset(1))));
                }
                reference.horde.vel_x[i] = (sample(2) % (8 << 16)) as i32 - (4 << 16);
                reference.horde.vel_y[i] = (sample(3) % (8 << 16)) as i32 - (4 << 16);
                if cap == 0 || sample(4) % 7 == 0 {
                    reference.horde.state[i] = 0;
                    reference.horde.respawn_at[i] = sample(5) % 7;
                }
            }
            let snapshot = Snapshot {
                world: reference.clone(),
            };
            let mut single = CpuSim::new(&reference.params, Threads::Single);
            let mut multi = CpuSim::new(&reference.params, Threads::Multi);
            single.restore(&snapshot);
            multi.restore(&snapshot);
            let mut expected = reference.horde.clone();
            let mut actual = expected.clone();
            for tick in 0..12 {
                let input = [[1, 0], [0, 1], [-1, -1]][tick % 3];
                move_player(&mut reference, input);
                build_grid(&reference, &mut grid);
                integrate(&reference, &grid, &mut expected);
                sorted.integrate(&reference, &mut actual, tick % 2 == 0);
                assert_eq!(actual, expected, "integration at seed {seed}, tick {tick}");

                std::mem::swap(&mut reference.horde, &mut expected);
                advance(&mut reference);
                assert_eq!(single.tick(input), reference.hash(), "single tick {tick}");
                assert_eq!(multi.tick(input), reference.hash(), "multi tick {tick}");
                assert_eq!(single.world().horde, reference.horde);
                assert_eq!(multi.world().horde, reference.horde);
            }
        }
    });
}

#[test]
fn squared_speed_check_preserves_the_integer_sqrt_boundary() {
    let mut w = world(3);
    let max = Fx::ONE.0;
    w.params.enemy.accel = Fx::ZERO;
    w.params.enemy.max_speed = Fx(max);
    w.horde.vel_x = vec![max - 1, max, max + 1];
    w.horde.vel_y = vec![0, 1, 0];

    let mut next = w.horde.clone();
    SortedSteering::default().integrate(&w, &mut next, false);

    assert_eq!(next.vel_x, [max - 1, max, max]);
    assert_eq!(next.vel_y, [0, 1, 0]);
}
