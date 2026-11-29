use sim::{CpuSim, Simulator, Threads, load_scenario, run};

fn setup() -> (sim::Scenario, CpuSim) {
    let s = load_scenario(include_str!("data/minimal.json")).unwrap();
    let c = CpuSim::new(&s.validate().unwrap(), Threads::Single);
    (s, c)
}

#[test]
fn run_is_repeatable() {
    let (s, mut a) = setup();
    let (_, mut b) = setup();
    let ha = run(&mut a, &s, 100);
    assert_eq!(ha.len(), 100);
    assert_eq!(ha, run(&mut b, &s, 100));
    assert_eq!(a.tick_index(), 100);
    assert_eq!(a.state_hash(), *ha.last().unwrap());
}

#[test]
fn snapshot_and_restore_replay_the_same_hashes() {
    let (s, mut sim) = setup();
    run(&mut sim, &s, 40);
    let snap = sim.snapshot();
    let full = run(&mut sim, &s, 60);
    sim.restore(&snap);
    assert_eq!(sim.tick_index(), 40);
    assert_eq!(run(&mut sim, &s, 60), full);
}
