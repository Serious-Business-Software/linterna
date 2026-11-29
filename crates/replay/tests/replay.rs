use fixed::StateHash;
use replay::{Replay, VerifyError, first_divergence, load_replay, record, verify};
use sim::{CpuSim, Simulator, Threads, load_scenario};

fn scenario() -> sim::Scenario {
    load_scenario(include_str!("../../sim/tests/data/minimal.json")).unwrap()
}

fn fresh(s: &sim::Scenario, threads: Threads) -> CpuSim {
    CpuSim::new(&s.validate().unwrap(), threads)
}

fn recorded() -> Replay {
    let s = scenario();
    record(&s, &mut fresh(&s, Threads::Single), 200)
}

fn roundtrip(r: &Replay) -> Replay {
    load_replay(&serde_json::to_string(r).unwrap()).unwrap()
}

#[test]
fn a_recorded_replay_verifies_on_single_and_multi() {
    let r = roundtrip(&recorded());
    assert_eq!((r.version, r.inputs.len(), r.hashes.len()), (1, 200, 200));
    for threads in [Threads::Single, Threads::Multi] {
        assert_eq!(verify(&r, &mut fresh(&r.scenario, threads)), Ok(None));
    }
}

#[test]
fn a_flipped_input_diverges_at_that_tick() {
    let mut r = recorded();
    r.inputs[120] = [-r.inputs[120][0] - 1, 1];
    let d = verify(&r, &mut fresh(&r.scenario, Threads::Single))
        .unwrap()
        .unwrap();
    assert_eq!(d.tick, 120);
    assert_eq!(d.expected, recorded().hashes[120]);
    assert_ne!(d.expected, d.actual);
}

#[test]
fn first_divergence_handles_equal_prefix_and_differing() {
    let h = |n: u32| StateHash { a: n, b: n };
    let a = [h(1), h(2), h(3)];
    assert_eq!(first_divergence(&a, &a), None);
    assert_eq!(first_divergence(&a, &a[..2]), Some(2));
    assert_eq!(first_divergence(&a[..1], &a), Some(1));
    assert_eq!(first_divergence(&a, &[h(1), h(9), h(3)]), Some(1));
}

#[test]
fn load_replay_rejects_bad_files_with_a_path() {
    let good = serde_json::to_value(recorded()).unwrap();
    let err = |edit: &dyn Fn(&mut serde_json::Value)| {
        let mut v = good.clone();
        edit(&mut v);
        load_replay(&v.to_string()).unwrap_err().path
    };
    assert_eq!(err(&|v| v["version"] = 2.into()), "$.version");
    assert_eq!(
        err(&|v| drop(v["inputs"].as_array_mut().unwrap().pop())),
        "$.inputs"
    );
    assert_eq!(err(&|v| v["hashes"][3] = "xyz".into()), "$.hashes[3]");
    assert_eq!(
        err(&|v| v["scenario"]["capacity"] = 0.into()),
        "$.scenario.capacity"
    );
    assert_eq!(err(&|v| v["extra"] = 1.into()), "$");
    assert_eq!(load_replay("not json").unwrap_err().path, "$");
}

#[test]
fn uppercase_hashes_verify() {
    let mut r = recorded();
    for h in &mut r.hashes {
        *h = h.to_uppercase();
    }
    let r = roundtrip(&r);
    assert_eq!(
        verify(&r, &mut fresh(&r.scenario, Threads::Single)),
        Ok(None)
    );
}

#[test]
fn verify_requires_a_fresh_simulator() {
    let r = recorded();
    let mut sim = fresh(&r.scenario, Threads::Single);
    sim.tick([0, 0]);
    assert_eq!(verify(&r, &mut sim), Err(VerifyError::NotFresh { tick: 1 }));
}
