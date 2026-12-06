mod support;

use std::path::Path;
use std::sync::Mutex;
use support::TempRepo;
use xtask::Status;
use xtask::Tier;
use xtask::gate::checks::determinism::run_all_phased;

fn scenario(name: &str, capacity: u32) -> String {
    format!(
        r#"{{
  "name": "{name}", "seed": 7, "ticks": 40,
  "arena": {{ "origin_chunk": [0, 0], "size_chunks": [1, 1] }},
  "capacity": {capacity},
  "spawn": {{ "kind": "uniform" }},
  "enemy": {{ "radius": "0.5", "max_speed": "0.2", "accel": "0.1", "separation": "0.5", "max_neighbors": 16, "health": 30, "respawn_delay": 20 }},
  "player": {{ "start": ["512", "512"], "radius": "1", "speed": "0.25", "aura_radius": "6", "aura_damage": 1, "contact_damage": 1 }},
  "script": [{{ "ticks": 20, "move": [1, 0] }}]
}}"#
    )
}

fn built() -> (bool, String) {
    (true, String::new())
}

fn stem(p: &Path) -> String {
    p.file_stem().unwrap().to_string_lossy().into_owned()
}

/// Tuning a, b, c and held-out x, y; the events in the order they happened.
fn phased(between_ok: bool) -> (Vec<String>, Status, String) {
    let repo = TempRepo::new();
    std::fs::create_dir_all(repo.path.join("scenarios")).unwrap();
    let held = repo.path.join("corpus/held-out");
    std::fs::create_dir_all(&held).unwrap();
    for name in ["a", "b", "c"] {
        std::fs::write(
            repo.path.join(format!("scenarios/{name}.json")),
            scenario(name, 300),
        )
        .unwrap();
    }
    for name in ["x", "y"] {
        std::fs::write(held.join(format!("{name}.json")), scenario(name, 300)).unwrap();
    }
    let events = Mutex::new(Vec::new());
    let run_one = |p: &Path, _: &str, _: Option<usize>| {
        events.lock().unwrap().push(format!("start {}", stem(p)));
        std::thread::sleep(std::time::Duration::from_millis(30));
        events.lock().unwrap().push(format!("end {}", stem(p)));
        (true, r#"{"ok": true}"#.to_string())
    };
    let between = || {
        events.lock().unwrap().push("between".into());
        between_ok
    };
    let (status, detail) = run_all_phased(
        &repo.path,
        &held,
        true,
        Tier::Step,
        &built,
        &run_one,
        12,
        &between,
    )
    .unwrap();
    (events.into_inner().unwrap(), status, detail)
}

#[test]
fn every_tuning_run_ends_before_the_first_held_out_run_starts() {
    let (events, status, detail) = phased(true);
    let at = |e: &str| events.iter().position(|x| x == e).unwrap();
    for t in ["a", "b", "c"] {
        assert!(at(&format!("end {t}")) < at("between"), "{events:?}");
    }
    for h in ["x", "y"] {
        assert!(at("between") < at(&format!("start {h}")), "{events:?}");
    }
    assert_eq!(status, Status::Pass, "{detail}");
    let order: Vec<&str> = ["a ", "b ", "c ", "x ", "y "]
        .iter()
        .map(|n| detail.find(n).map_or("", |_| *n))
        .collect();
    assert!(order.iter().all(|n| !n.is_empty()), "{detail}");
}

#[test]
fn held_out_runs_never_start_when_the_barrier_fails() {
    let (events, status, detail) = phased(false);
    assert!(
        !events.iter().any(|e| e == "start x" || e == "start y"),
        "{events:?}"
    );
    assert_eq!(status, Status::Fail);
    assert!(detail.contains("x: failed"), "{detail}");
}
