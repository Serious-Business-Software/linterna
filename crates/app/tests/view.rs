use app::view::{copy_world, lerp_pos};
use fixed::{Fx, WorldPos};
use sim::{CpuSim, Threads, load_scenario, run};

#[test]
fn copy_world_makes_an_equal_world_and_reuses_the_buffers() {
    let s = load_scenario(include_str!("data/minimal.json")).unwrap();
    let mut sim = CpuSim::new(&s.validate().unwrap(), Threads::Single);
    let mut dst = sim.world().clone();
    run(&mut sim, &s, 30);
    let ptr = dst.horde.state.as_ptr();
    copy_world(&mut dst, sim.world());
    assert_eq!(dst.hash(), sim.world().hash());
    assert_eq!(dst.horde.state.as_ptr(), ptr);
}

#[test]
fn lerp_pos_crosses_a_chunk_boundary_without_a_jump() {
    let a = WorldPos {
        chunk: [0, 0],
        local: [Fx::from_int(1000), Fx::ZERO],
    };
    let b = WorldPos {
        chunk: [1, 0],
        local: [Fx::from_int(40), Fx::ZERO],
    };
    let mid = lerp_pos(a, b, 0.5);
    let d = a.delta_to(mid);
    assert!(
        (d.x.0 as f32 / 65536.0 - 32.0).abs() < 0.01,
        "half of 64 units, got {}",
        d.x.0
    );
    assert_eq!(lerp_pos(a, b, 0.0), a);
}
