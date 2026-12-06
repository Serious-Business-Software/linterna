use fixed::{Fx, WorldPos, rand};
use sim::cpu::with_thread_count;
use sim::grid::{CountingGrid, Grid, build_grid_with};
use sim::{World, load_scenario, spawn_world};

fn random_world(n: u32, size: [u32; 2], seed: u32) -> World {
    let mut json: serde_json::Value =
        serde_json::from_str(include_str!("data/minimal.json")).unwrap();
    json["arena"]["size_chunks"] = serde_json::json!(size);
    let mut params = load_scenario(&json.to_string())
        .unwrap()
        .validate()
        .unwrap();
    params.capacity = n;
    let mut world = spawn_world(&params);
    for i in 0..n {
        let sample = |stream| rand(seed, 0, i, stream);
        // Use a few columns and rows so equal keys span chunk boundaries in the sort.
        let coord = |axis: usize| Fx::from_int((sample(axis as u32) % 19) as i32 * 64 - 64);
        world
            .horde
            .set_pos(i as usize, WorldPos::from_units(coord(0), coord(1)));
        if sample(2) % 5 == 0 {
            world.horde.state[i as usize] = 0;
        }
    }
    world
}

#[test]
fn counting_grid_matches_comparison_grid() {
    with_thread_count(4, || {
        let mut builder = CountingGrid::default();
        let mut expected = Grid::default();
        let mut single = random_world(1, [1, 1], 2);
        single.horde.state.fill(sim::STATE_ALIVE);
        let mut clump = random_world(32_769, [2, 1], 7);
        for i in 0..clump.horde.state.len() {
            clump.horde.set_pos(
                i,
                WorldPos::from_units(Fx::from_int(777), Fx::from_int(555)),
            );
        }
        clump.horde.state.fill(sim::STATE_ALIVE);
        let mut dead = random_world(16_385, [1, 1], 13);
        dead.horde.state.fill(0);
        let worlds = [
            random_world(43, [1, 1], 91),
            clump,
            random_world(33_703, [1, 2], 36),
            dead,
            random_world(0, [2, 1], 11),
            single,
            random_world(16_384, [2, 2], 28),
        ];
        for (case, world) in worlds.iter().enumerate() {
            build_grid_with(world, &mut expected, false);
            for par in [false, true] {
                let actual = builder.build(world, par);
                assert_eq!(
                    (actual.width, actual.height),
                    (expected.width, expected.height)
                );
                assert_eq!(actual.keys, expected.keys, "keys, case {case}, par={par}");
                assert_eq!(
                    actual.cell_start, expected.cell_start,
                    "starts, case {case}, par={par}"
                );
                assert_eq!(
                    actual.cell_end, expected.cell_end,
                    "ends, case {case}, par={par}"
                );
            }
        }
    });
}
