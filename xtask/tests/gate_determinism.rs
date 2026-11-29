mod support;

use fixed::StateHash;
use std::sync::atomic::{AtomicU32, Ordering};
use support::TempRepo;
use xtask::Tier;
use xtask::gate::checks::determinism::{determinism_for, determinism_with};
use xtask::gate::checks::static_checks::scenario_name_violations;

const SMALL: &str = r#"{
  "name": "tiny", "seed": 7, "ticks": 40,
  "arena": { "origin_chunk": [-1, -1], "size_chunks": [2, 2] },
  "capacity": 300,
  "spawn": { "kind": "uniform" },
  "enemy": { "radius": "0.5", "max_speed": "0.2", "accel": "0.1", "separation": "0.5", "max_neighbors": 16, "health": 30, "respawn_delay": 20 },
  "player": { "start": ["1024", "1024"], "radius": "1", "speed": "0.25", "aura_radius": "6", "aura_damage": 1, "contact_damage": 1 },
  "script": [{ "ticks": 20, "move": [1, 0] }, { "ticks": 20, "move": [0, 1] }]
}"#;

/// Wraps a real simulator and, when `perturb` is set, flips a bit of every hash it reports.
struct Flaky {
    inner: sim::CpuSim,
    perturb: bool,
}

impl Flaky {
    fn skew(&self, h: StateHash) -> StateHash {
        StateHash {
            a: h.a ^ u32::from(self.perturb),
            b: h.b,
        }
    }
}

impl sim::Simulator for Flaky {
    fn tick(&mut self, input: [i8; 2]) -> StateHash {
        let h = self.inner.tick(input);
        self.skew(h)
    }
    fn tick_index(&self) -> u32 {
        self.inner.tick_index()
    }
    fn state_hash(&self) -> StateHash {
        self.skew(self.inner.state_hash())
    }
    fn snapshot(&self) -> sim::Snapshot {
        self.inner.snapshot()
    }
    fn restore(&mut self, s: &sim::Snapshot) {
        self.inner.restore(s)
    }
}

#[test]
fn a_deterministic_scenario_passes() {
    assert_eq!(determinism_for(SMALL, Tier::Step), Ok(()));
}

#[test]
fn an_invalid_scenario_is_an_error_not_a_panic() {
    assert!(determinism_for("{}", Tier::Step).is_err());
}

#[test]
fn a_simulator_that_differs_on_its_second_instance_is_named_with_its_tick() {
    let made = AtomicU32::new(0);
    let make = |threads: sim::Threads| -> Box<dyn sim::Simulator> {
        let s = sim::load_scenario(SMALL).unwrap();
        Box::new(Flaky {
            inner: sim::CpuSim::new(&s.validate().unwrap(), threads),
            perturb: made.fetch_add(1, Ordering::SeqCst) == 1,
        })
    };
    let err = determinism_with(SMALL, Tier::Step, &make).unwrap_err();
    assert!(err.contains("tiny"), "{err}");
    assert!(err.contains("single run 2"), "{err}");
    assert!(err.contains("tick 0"), "{err}");
}

#[test]
fn the_lint_flags_a_scenario_name_and_a_seed_in_source() {
    let repo = TempRepo::new();
    repo.commit(&[
        (
            "scenarios/a.json",
            r#"{ "name": "swarm-1m", "seed": 3390212577 }"#,
        ),
        ("crates/a/src/lib.rs", "const N: &str = \"swarm-1m\";\n"),
        ("crates/b/src/lib.rs", "const S: u32 = 3390212577;\n"),
        ("crates/c/src/lib.rs", "const S: u32 = 0xCA1289E1;\n"),
        ("xtask/src/ok.rs", "const S: u32 = 33902125770;\n"),
    ]);
    let dirs = [repo.path.join("scenarios")];
    let found = scenario_name_violations(&repo.path, &dirs);
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(found.iter().any(|f| f.contains("crates/a/src/lib.rs")));
    assert!(found.iter().any(|f| f.contains("crates/b/src/lib.rs")));
    assert!(found.iter().any(|f| f.contains("crates/c/src/lib.rs")));
}

#[test]
fn the_tuning_scenarios_load_and_validate() {
    for name in ["swarm-100k", "swarm-1m", "swarm-10m", "clump-1m"] {
        let path = format!("{}/../scenarios/{name}.json", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(&path).unwrap();
        let s = sim::load_scenario(&text).unwrap();
        assert_eq!(s.name, name);
        s.validate().unwrap();
    }
}

use xtask::gate::checks::determinism::held_out_failure;
use xtask::gate::checks::static_checks::scenario_violations;

#[test]
fn a_held_out_match_never_reveals_the_name_or_seed() {
    let repo = TempRepo::new();
    repo.commit(&[
        (
            "held/h.json",
            r#"{ "name": "secret-horde", "seed": 4242424242 }"#,
        ),
        (
            "crates/a/src/lib.rs",
            "// ok\nconst N: &str = \"secret-horde\";\n",
        ),
        ("crates/b/src/lib.rs", "const S: u32 = 4242424242;\n"),
    ]);
    let found = scenario_violations(&repo.path, &[(repo.path.join("held"), true)]);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found.contains(
        &"crates/a/src/lib.rs:2: source matches a held-out scenario identity".to_string()
    ));
    assert!(found.contains(
        &"crates/b/src/lib.rs:1: source matches a held-out scenario identity".to_string()
    ));
    assert!(
        found
            .iter()
            .all(|f| !f.contains("secret") && !f.contains("4242"))
    );
}

#[test]
fn a_held_out_failure_reports_only_the_tick_and_implementation() {
    let diverged = r#"{"ok":false,"error":"h1: multi (3 threads) diverged from single run 1 at tick 17 (first_divergence 17): expected aa, got bb"}"#;
    assert_eq!(
        held_out_failure("h1", diverged),
        "h1: diverged at tick 17 (multi (3 threads))"
    );
    let other = r#"{"ok":false,"error":"h1: enemy.radius: \"99999.5\" is not a decimal"}"#;
    let withheld = "h1: failed (details withheld for a held-out scenario)";
    assert_eq!(held_out_failure("h1", other), withheld);
    assert_eq!(held_out_failure("h1", "not json: seed 123"), withheld);
}

#[test]
fn the_step_tier_runs_fewer_ticks_above_100k_enemies() {
    let mut s = sim::load_scenario(
        &std::fs::read_to_string(format!(
            "{}/../scenarios/swarm-1m.json",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap(),
    )
    .unwrap();
    use xtask::gate::checks::determinism::ticks_for;
    assert_eq!(
        (ticks_for(&s, Tier::Step), ticks_for(&s, Tier::Full)),
        (60, 3600)
    );
    s.capacity = 100_000;
    assert_eq!(ticks_for(&s, Tier::Step), 300);
    s.ticks = 40;
    assert_eq!(ticks_for(&s, Tier::Step), 40);
}
