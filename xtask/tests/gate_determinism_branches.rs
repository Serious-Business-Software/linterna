use fixed::StateHash;
use std::sync::atomic::{AtomicU32, Ordering};
use xtask::Tier;
use xtask::gate::checks::determinism::{determinism_with, held_out_failure};

const SMALL: &str = r#"{
  "name": "tiny", "seed": 7, "ticks": 40,
  "arena": { "origin_chunk": [-1, -1], "size_chunks": [2, 2] },
  "capacity": 300,
  "spawn": { "kind": "uniform" },
  "enemy": { "radius": "0.5", "max_speed": "0.2", "accel": "0.1", "separation": "0.5", "max_neighbors": 16, "health": 30, "respawn_delay": 20 },
  "player": { "start": ["1024", "1024"], "radius": "1", "speed": "0.25", "aura_radius": "6", "aura_damage": 1, "contact_damage": 1 },
  "script": [{ "ticks": 20, "move": [1, 0] }, { "ticks": 20, "move": [0, 1] }]
}"#;

/// From tick 7 on, the hashes it reports differ: from `tick()` always, or only after a `restore` (the seek path).
struct Flaky {
    inner: sim::CpuSim,
    perturb: bool,
    after_restore: bool,
    restored: bool,
}

impl sim::Simulator for Flaky {
    fn tick(&mut self, input: [i8; 2]) -> StateHash {
        let h = self.inner.tick(input);
        let late = self.inner.tick_index() > 7;
        let flip = self.perturb && !self.after_restore && late;
        StateHash {
            a: h.a ^ u32::from(flip),
            b: h.b,
        }
    }
    fn tick_index(&self) -> u32 {
        self.inner.tick_index()
    }
    fn state_hash(&self) -> StateHash {
        let h = self.inner.state_hash();
        let flip = self.perturb && self.after_restore && self.restored && self.tick_index() > 7;
        StateHash {
            a: h.a ^ u32::from(flip),
            b: h.b,
        }
    }
    fn snapshot(&self) -> sim::Snapshot {
        self.inner.snapshot()
    }
    fn restore(&mut self, s: &sim::Snapshot) {
        self.restored = true;
        self.inner.restore(s)
    }
}

/// Makes simulators in the order the check asks for them: 0 record, 1 single run 2 (which also seeks),
/// 2 multi on the default pool, 3 multi on 3 threads, 4 replay verify. Only instance `bad` is perturbed.
fn caught(bad: u32, after_restore: bool) -> String {
    let made = AtomicU32::new(0);
    let make = |threads: sim::Threads| -> Box<dyn sim::Simulator> {
        let s = sim::load_scenario(SMALL).unwrap();
        Box::new(Flaky {
            inner: sim::CpuSim::new(&s.validate().unwrap(), threads),
            perturb: made.fetch_add(1, Ordering::SeqCst) == bad,
            after_restore,
            restored: false,
        })
    };
    determinism_with(SMALL, Tier::Step, &make).unwrap_err()
}

#[test]
fn every_comparison_catches_a_late_perturbation_at_its_tick() {
    for (bad, label) in [
        (1, "single run 2 diverged"),
        (2, "multi (default pool) diverged"),
        (3, "multi (3 threads) diverged"),
        (4, "replay diverged at tick 7"),
    ] {
        let err = caught(bad, false);
        assert!(err.contains(label), "instance {bad}: {err}");
        assert!(err.contains("tick 7"), "instance {bad}: {err}");
    }
}

#[test]
fn a_seek_that_lands_on_a_different_state_is_caught() {
    let err = caught(1, true);
    assert!(err.contains("seek to tick 13 diverged"), "{err}");
}

#[test]
fn held_out_failures_use_a_fixed_label_never_the_message_text() {
    let line = |what: &str| format!(r#"{{"ok":false,"error":"h: {what} at tick 13: expected 1"}}"#);
    for (what, label) in [
        ("seek to tick 13 diverged from single run 1", "seek"),
        (
            "multi (3 threads) diverged from single run 1",
            "multi (3 threads)",
        ),
        ("replay diverged", "replay"),
    ] {
        assert_eq!(
            held_out_failure("h", &line(what)),
            format!("h: diverged at tick 13 ({label})")
        );
    }
    let odd = line("enemy.radius \"7.25\" diverged");
    let out = held_out_failure("h", &odd);
    assert!(out.contains("withheld") && !out.contains("7.25"), "{out}");
}
