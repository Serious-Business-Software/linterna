use fixed::StateHash;
use std::sync::atomic::{AtomicU32, Ordering};
use xtask::Tier;
use xtask::gate::checks::determinism::{determinism_for, determinism_with};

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
