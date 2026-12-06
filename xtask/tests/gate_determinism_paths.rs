mod support;

use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use support::TempRepo;
use xtask::Status;
use xtask::Tier;
use xtask::gate::checks::determinism::run_all_with;

fn scenario(capacity: u32) -> String {
    format!(
        r#"{{
  "name": "p", "seed": 5, "ticks": 40,
  "arena": {{ "origin_chunk": [0, 0], "size_chunks": [1, 1] }},
  "capacity": {capacity},
  "spawn": {{ "kind": "uniform" }},
  "enemy": {{ "radius": "0.5", "max_speed": "0.2", "accel": "0.1", "separation": "0.5", "max_neighbors": 16, "health": 30, "respawn_delay": 20 }},
  "player": {{ "start": ["512", "512"], "radius": "1", "speed": "0.25", "aura_radius": "6", "aura_damage": 1, "contact_damage": 1 }},
  "script": [{{ "ticks": 20, "move": [1, 0] }}]
}}"#
    )
}

const GOOD: &str = r#"{"ok":true,"seconds":0.5}"#;

fn built() -> (bool, String) {
    (true, String::new())
}

/// A checkout with `scenarios/<name>.json` for each `(name, capacity)`, and its path.
fn checkout(files: &[(&str, u32)]) -> TempRepo {
    let repo = TempRepo::new();
    std::fs::create_dir_all(repo.path.join("scenarios")).unwrap();
    for (name, capacity) in files {
        let path = repo.path.join(format!("scenarios/{name}.json"));
        std::fs::write(path, scenario(*capacity)).unwrap();
    }
    repo
}

fn go(
    repo: &TempRepo,
    held: &Path,
    frozen: bool,
    tier: Tier,
    run: &dyn Fn(&Path, &str) -> (bool, String),
) -> (Status, String) {
    run_all_with(&repo.path, held, frozen, tier, &built, run).unwrap()
}

#[test]
fn good_subprocesses_pass_with_a_note_when_not_frozen() {
    let repo = checkout(&[("a", 100)]);
    let held = repo.path.join("held");
    let (status, detail) = go(&repo, &held, false, Tier::Step, &|_, _| (true, GOOD.into()));
    assert_eq!(status, Status::Pass, "{detail}");
    assert!(detail.contains("note: held-out directory"), "{detail}");
    assert!(detail.contains("a "), "{detail}");
}

#[test]
fn a_nonzero_exit_fails() {
    let repo = checkout(&[("a", 100)]);
    let held = repo.path.join("held");
    let run = |_: &Path, _: &str| (false, r#"{"ok":false,"error":"a: boom"}"#.to_string());
    let (status, detail) = go(&repo, &held, false, Tier::Step, &run);
    assert_eq!(status, Status::Fail);
    assert!(detail.contains("a: "), "{detail}");
}

#[test]
fn garbage_output_with_a_zero_exit_fails() {
    let repo = checkout(&[("a", 100)]);
    let held = repo.path.join("held");
    for out in ["", "all fine", "{not json", r#"{"ok":false}"#] {
        let (status, _) = go(&repo, &held, false, Tier::Step, &|_, _| (true, out.into()));
        assert_eq!(status, Status::Fail, "{out:?}");
    }
}

#[test]
fn an_empty_or_missing_scenario_set_fails() {
    let empty = checkout(&[]);
    let held = empty.path.join("held");
    let run = |_: &Path, _: &str| (true, GOOD.to_string());
    assert_eq!(go(&empty, &held, false, Tier::Step, &run).0, Status::Fail);
    let missing = TempRepo::new();
    let result = run_all_with(&missing.path, &held, false, Tier::Step, &built, &run);
    assert!(
        result.is_err(),
        "a missing scenarios/ must not read as an empty set"
    );
}

#[test]
fn a_missing_held_out_directory_fails_only_when_frozen() {
    let repo = checkout(&[("a", 100)]);
    let held = repo.path.join("held");
    let run = |_: &Path, _: &str| (true, GOOD.to_string());
    assert_eq!(go(&repo, &held, true, Tier::Step, &run).0, Status::Fail);
    assert_eq!(go(&repo, &held, false, Tier::Step, &run).0, Status::Pass);
}

#[test]
fn an_empty_held_out_directory_fails_once_frozen() {
    let repo = checkout(&[("a", 100)]);
    let held = repo.path.join("held");
    std::fs::create_dir_all(&held).unwrap();
    let run = |_: &Path, _: &str| (true, GOOD.to_string());
    assert_eq!(go(&repo, &held, true, Tier::Step, &run).0, Status::Fail);
    assert_eq!(go(&repo, &held, false, Tier::Step, &run).0, Status::Pass);
}

#[test]
fn a_held_out_failure_never_echoes_the_subprocess_line() {
    let repo = checkout(&[("a", 100)]);
    let held = repo.path.join("held");
    std::fs::create_dir_all(&held).unwrap();
    std::fs::write(held.join("h.json"), scenario(100)).unwrap();
    let run = |p: &Path, _: &str| {
        if p.ends_with("h.json") {
            (
                false,
                r#"{"ok":false,"error":"h: seed 987654321 bad"}"#.to_string(),
            )
        } else {
            (true, GOOD.to_string())
        }
    };
    let (status, detail) = go(&repo, &held, true, Tier::Step, &run);
    assert_eq!(status, Status::Fail);
    assert!(detail.contains("h: failed (details withheld"), "{detail}");
    assert!(!detail.contains("987654321"), "{detail}");
}

#[test]
fn the_step_tier_skips_scenarios_above_a_million_enemies() {
    let repo = checkout(&[("small", 100), ("huge", 2_000_000)]);
    let held = repo.path.join("held");
    let calls = AtomicU32::new(0);
    let run = |p: &Path, tier: &str| {
        assert!(!p.ends_with("huge.json") || tier == "full");
        calls.fetch_add(1, Ordering::SeqCst);
        (true, GOOD.to_string())
    };
    assert_eq!(go(&repo, &held, false, Tier::Step, &run).0, Status::Pass);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(go(&repo, &held, false, Tier::Full, &run).0, Status::Pass);
    assert_eq!(calls.load(Ordering::SeqCst), 3);
}

#[test]
fn a_step_tier_with_only_huge_scenarios_runs_none_and_fails() {
    let repo = checkout(&[("huge", 2_000_000)]);
    let held = repo.path.join("held");
    let run = |_: &Path, _: &str| (true, GOOD.to_string());
    assert_eq!(go(&repo, &held, false, Tier::Step, &run).0, Status::Fail);
}

#[test]
fn a_failed_build_fails() {
    let repo = checkout(&[("a", 100)]);
    let held = repo.path.join("held");
    let build = || (false, "no".to_string());
    let run = |_: &Path, _: &str| (true, GOOD.to_string());
    let (status, _) = run_all_with(&repo.path, &held, false, Tier::Step, &build, &run).unwrap();
    assert_eq!(status, Status::Fail);
}
