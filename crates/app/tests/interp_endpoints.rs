use app::view::{Interp, copy_world};
use render::from_sim::build_instances;
use render::present::Camera;
use sim::{CpuSim, Horde, Simulator, Threads, World};

fn sim() -> CpuSim {
    let json = include_str!("data/minimal.json");
    let resolved = sim::load_scenario(json).unwrap().validate().unwrap();
    CpuSim::new(&resolved, Threads::Single)
}

fn positions(h: &Horde) -> [Vec<i32>; 4] {
    [
        h.chunk_x.clone(),
        h.chunk_y.clone(),
        h.local_x.clone(),
        h.local_y.clone(),
    ]
}

/// The fields interpolation reads from the earlier world.
fn drawn(w: &World) -> (u32, fixed::WorldPos, [Vec<i32>; 4], Vec<u32>) {
    (
        w.tick,
        w.player.pos,
        positions(&w.horde),
        w.horde.state.clone(),
    )
}

#[test]
fn the_endpoints_are_the_positions_before_and_after_the_tick() {
    let mut s = sim();
    let mut interp = Interp::new(s.world());
    for t in 0..100u32 {
        let before = drawn(s.world());
        let input = [(t % 3) as i8 - 1, 1];
        interp.tick(&mut s, input);
        assert_eq!(drawn(interp.prev()), before, "prev at tick {t}");
        assert_eq!(s.world().tick, before.0 + 1);
    }
}

#[test]
fn prev_after_a_tick_equals_curr_before_it() {
    let mut s = sim();
    let mut interp = Interp::new(s.world());
    interp.tick(&mut s, [1, 0]);
    let old_curr = drawn(s.world());
    interp.tick(&mut s, [0, 1]);
    assert_eq!(drawn(interp.prev()), old_curr);
    assert_ne!(drawn(interp.prev()), drawn(s.world()));
}

#[test]
fn ticking_through_interp_keeps_the_hashes() {
    let (mut a, mut b) = (sim(), sim());
    let mut interp = Interp::new(a.world());
    for t in 0..100u32 {
        let input = [1, (t % 2) as i8];
        assert_eq!(interp.tick(&mut a, input), b.tick(input), "tick {t}");
    }
}

#[test]
fn the_drawn_instances_match_a_full_world_copy() {
    let (mut s, mut reference) = (sim(), sim());
    let mut interp = Interp::new(s.world());
    let mut copied = reference.world().clone();
    let camera = Camera::fit_arena(&s.world().params, 1.5);
    let (mut got, mut want) = (Vec::new(), Vec::new());
    for t in 0..100u32 {
        let input = [1, (t % 2) as i8 - 1];
        interp.tick(&mut s, input);
        copy_world(&mut copied, reference.world());
        reference.tick(input);
        for f in [0.0, 0.25, 0.5, 0.999] {
            build_instances(interp.prev(), s.world(), f, &camera, &mut got);
            build_instances(&copied, reference.world(), f, &camera, &mut want);
            assert_eq!(got, want, "tick {t} fraction {f}");
        }
    }
}
