use fixed::StateHash;
use sim::seek::{SeekError, Timeline};
use sim::{CpuSim, Simulator, Threads, load_scenario};

fn scenario() -> sim::Scenario {
    load_scenario(include_str!("data/minimal.json")).unwrap()
}

fn fresh(s: &sim::Scenario) -> CpuSim {
    CpuSim::new(&s.validate().unwrap(), Threads::Single)
}

/// Runs 300 ticks recording every 50; returns the timeline and `hashes[t]` = hash at tick `t`.
fn straight_run(s: &sim::Scenario) -> (Timeline, Vec<StateHash>) {
    let mut sim = fresh(s);
    let mut tl = Timeline::new(&sim, 50);
    let mut hashes = vec![sim.state_hash()];
    for _ in 0..300 {
        sim.tick(s.input_at(sim.tick_index()));
        hashes.push(sim.state_hash());
        tl.record(&sim);
    }
    (tl, hashes)
}

#[test]
fn seek_matches_the_straight_run_and_works_backwards() {
    let s = scenario();
    let (tl, hashes) = straight_run(&s);
    let mut sim = fresh(&s);
    for t in [0, 1, 137, 250, 300, 137, 0, 299, 50] {
        assert_eq!(
            tl.seek(&mut sim, &s, None, t),
            Ok(hashes[t as usize]),
            "tick {t}"
        );
        assert_eq!(sim.tick_index(), t);
    }
}

#[test]
fn seek_uses_recorded_inputs_by_absolute_tick() {
    let s = scenario();
    let inputs: Vec<[i8; 2]> = (0..300).map(|t| [(t % 3) as i8 - 1, 1]).collect();
    let mut sim = fresh(&s);
    let mut tl = Timeline::new(&sim, 50);
    let mut hashes = vec![sim.state_hash()];
    for input in &inputs {
        sim.tick(*input);
        hashes.push(sim.state_hash());
        tl.record(&sim);
    }
    let mut other = fresh(&s);
    for t in [200, 75, 300] {
        assert_eq!(
            tl.seek(&mut other, &s, Some(&inputs), t),
            Ok(hashes[t as usize])
        );
    }
}

#[test]
fn seeking_below_the_earliest_snapshot_is_an_error() {
    let s = scenario();
    let mut sim = fresh(&s);
    for _ in 0..70 {
        sim.tick(s.input_at(sim.tick_index()));
    }
    let tl = Timeline::new(&sim, 50);
    assert_eq!(
        tl.seek(&mut sim, &s, None, 69),
        Err(SeekError::NoSnapshot { tick: 69 })
    );
    assert_eq!(tl.seek(&mut sim, &s, None, 70), Ok(sim.state_hash()));
}
