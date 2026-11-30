use sim::{CpuSim, Simulator, Threads, load_scenario, run};

#[test]
fn world_matches_the_snapshot_without_cloning() {
    let s = load_scenario(include_str!("data/minimal.json")).unwrap();
    let mut sim = CpuSim::new(&s.validate().unwrap(), Threads::Single);
    run(&mut sim, &s, 25);
    let snap = sim.snapshot().world;
    let w = sim.world();
    assert_eq!(w.tick, snap.tick);
    assert_eq!(w.player, snap.player);
    assert_eq!(w.horde, snap.horde);
    assert_eq!(w.hash(), snap.hash());
}
