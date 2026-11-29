use fixed::StateHash;
use sim::cpu::with_thread_count;
use sim::{CpuSim, Scenario, Threads, load_scenario, run};

fn scenario(capacity: u32, ticks: u32) -> Scenario {
    let mut v: serde_json::Value = serde_json::from_str(include_str!("data/minimal.json")).unwrap();
    v["capacity"] = capacity.into();
    v["ticks"] = ticks.into();
    v["arena"]["size_chunks"] = serde_json::json!([4, 4]);
    v["player"]["start"] = serde_json::json!(["2048.0", "2048.0"]);
    v["script"] = serde_json::json!([
        { "ticks": ticks / 2, "move": [1, 0] },
        { "ticks": ticks - ticks / 2, "move": [0, 1] }
    ]);
    load_scenario(&v.to_string()).unwrap()
}

fn hashes(s: &Scenario, threads: Threads, n: usize, ticks: u32) -> Vec<StateHash> {
    let mut out = Vec::new();
    let mut go = || {
        let mut sim = CpuSim::new(&s.validate().unwrap(), threads);
        out = run(&mut sim, s, ticks);
    };
    if threads == Threads::Multi {
        with_thread_count(n, &mut go);
    } else {
        go();
    }
    out
}

fn check(capacity: u32, ticks: u32, counts: &[usize]) {
    let s = scenario(capacity, ticks);
    let single = hashes(&s, Threads::Single, 1, ticks);
    assert_eq!(single.len(), ticks as usize);
    for &n in counts {
        assert_eq!(hashes(&s, Threads::Multi, n, ticks), single, "threads {n}");
    }
}

#[test]
fn multi_matches_single_on_every_thread_count_small() {
    check(2_000, 50, &[1, 3, 14, 64]);
}

#[test]
fn capacity_one_under_many_threads_matches_single() {
    check(1, 100, &[64]);
}

#[test]
fn multi_matches_single_for_the_full_horde() {
    if cfg!(debug_assertions) {
        return;
    }
    check(20_000, 200, &[1, 3, 14, 64]);
}
