mod support;

use sim::{CpuSim, Threads};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;
use support::TempRepo;
use xtask::Status;
use xtask::Tier;
use xtask::gate::checks::determinism::{
    determinism_command, jobs_for, run_all_jobs, run_all_scheduled, run_all_with,
};

fn scenario(name: &str, seed: u32, capacity: u32) -> String {
    format!(
        r#"{{
  "name": "{name}", "seed": {seed}, "ticks": 40,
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

/// A checkout with five small scenarios.
fn checkout() -> TempRepo {
    let repo = TempRepo::new();
    std::fs::create_dir_all(repo.path.join("scenarios")).unwrap();
    for (i, name) in ["a", "b", "c", "d", "e"].iter().enumerate() {
        let path = repo.path.join(format!("scenarios/{name}.json"));
        let text = scenario(name, 7 + i as u32, 200 + 150 * i as u32);
        std::fs::write(path, text).unwrap();
    }
    repo
}

/// The multi-threaded hashes of one scenario file on a pool of `threads`, as hex.
fn hashes(path: &Path, threads: usize) -> Vec<String> {
    let text = std::fs::read_to_string(path).unwrap();
    let s = sim::load_scenario(&text).unwrap();
    let resolved = s.validate().unwrap();
    let mut out = Vec::new();
    sim::cpu::with_thread_count(threads, || {
        let mut sim = CpuSim::new(&resolved, Threads::Multi);
        out = sim::run(&mut sim, &s, 40);
    });
    out.iter().map(|h| h.to_hex()).collect()
}

fn name(path: &Path) -> String {
    path.file_stem().unwrap().to_string_lossy().into_owned()
}

#[test]
fn concurrent_scenarios_give_the_same_hashes_as_sequential_runs() {
    let repo = checkout();
    let held = repo.path.join("held");
    let sequential = Mutex::new(BTreeMap::new());
    let (status, _) = run_all_with(&repo.path, &held, false, Tier::Step, &built, &|p, _| {
        sequential.lock().unwrap().insert(name(p), hashes(p, 8));
        (true, r#"{"ok":true}"#.into())
    })
    .unwrap();
    assert_eq!(status, Status::Pass);
    let concurrent = Mutex::new(BTreeMap::new());
    let threads_seen = Mutex::new(Vec::new());
    let run = |p: &Path, _: &str, threads: usize| {
        threads_seen.lock().unwrap().push(threads);
        concurrent
            .lock()
            .unwrap()
            .insert(name(p), hashes(p, threads));
        (true, r#"{"ok":true}"#.to_string())
    };
    let (status, detail) =
        run_all_jobs(&repo.path, &held, false, Tier::Step, &built, &run, 3, 2).unwrap();
    assert_eq!(status, Status::Pass, "{detail}");
    let (sequential, concurrent) = (
        sequential.into_inner().unwrap(),
        concurrent.into_inner().unwrap(),
    );
    assert_eq!(sequential.len(), 5);
    assert_eq!(sequential, concurrent);
    assert_eq!(threads_seen.into_inner().unwrap(), vec![2; 5]);
    assert!(detail.contains("3 at a time, 2 threads each"), "{detail}");
}

#[test]
fn concurrent_runs_report_every_scenario_in_file_order() {
    let repo = checkout();
    let held = repo.path.join("held");
    let run = |p: &Path, _: &str, _: usize| {
        let n = name(p);
        std::thread::sleep(std::time::Duration::from_millis(if n == "a" {
            300
        } else {
            10
        }));
        match n.as_str() {
            "c" => (
                false,
                r#"{"ok":false,"error":"c: single run 2 diverged"}"#.to_string(),
            ),
            _ => (true, r#"{"ok":true}"#.to_string()),
        }
    };
    let (status, detail) =
        run_all_jobs(&repo.path, &held, false, Tier::Step, &built, &run, 4, 3).unwrap();
    assert_eq!(status, Status::Fail);
    assert!(detail.starts_with("c: "), "{detail}");
    let order: Vec<usize> = [", a ", ", b ", ", d ", ", e "]
        .iter()
        .map(|n| detail.find(n).expect(n))
        .collect();
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{detail}");
}

#[test]
fn a_build_failure_runs_nothing() {
    let repo = checkout();
    let held = repo.path.join("held");
    let ran = Mutex::new(0);
    let run = |_: &Path, _: &str, _: usize| {
        *ran.lock().unwrap() += 1;
        (true, r#"{"ok":true}"#.to_string())
    };
    let broken = || (false, "boom".to_string());
    let (status, detail) =
        run_all_jobs(&repo.path, &held, false, Tier::Step, &broken, &run, 3, 4).unwrap();
    assert_eq!(status, Status::Fail);
    assert!(detail.contains("boom"), "{detail}");
    assert_eq!(ran.into_inner().unwrap(), 0);
}

#[test]
fn jobs_and_threads_split_the_cores_and_never_use_three_threads() {
    assert_eq!(jobs_for(14, 3), (3, 4));
    assert_eq!(jobs_for(14, 1), (1, 14));
    assert_eq!(jobs_for(4, 5), (1, 4));
    assert_eq!(jobs_for(1, 3), (1, 2));
    assert_eq!(jobs_for(9, 3), (2, 4));
    for cores in 1..64 {
        for files in 0..8 {
            let (jobs, threads) = jobs_for(cores, files);
            assert!(jobs >= 1 && threads >= 2 && threads != 3, "{cores} {files}");
            assert!(
                jobs * threads <= cores.max(2) || jobs == 1,
                "{cores} {files}"
            );
        }
    }
}

/// Runs the scheduled check with a fake subprocess; returns the detail, the thread arguments seen and the highest
/// number of runs in flight at once.
fn scheduled(tier: Tier) -> (Status, String, Vec<Option<usize>>, usize) {
    scheduled_with(tier, 5, Some(14))
}

/// `scheduled` with only the first `keep` scenarios, the fake subprocess reporting the thread count it was given or
/// else `default` (none at all when `default` is `None` and none was given).
fn scheduled_with(
    tier: Tier,
    keep: usize,
    default: Option<usize>,
) -> (Status, String, Vec<Option<usize>>, usize) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let repo = checkout();
    for name in ["a", "b", "c", "d", "e"].iter().skip(keep) {
        std::fs::remove_file(repo.path.join(format!("scenarios/{name}.json"))).unwrap();
    }
    let held = repo.path.join("held");
    let (now, peak) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let seen = Mutex::new(Vec::new());
    let run = |_: &Path, _: &str, threads: Option<usize>| {
        let n = now.fetch_add(1, Ordering::SeqCst) + 1;
        peak.fetch_max(n, Ordering::SeqCst);
        seen.lock().unwrap().push(threads);
        std::thread::sleep(std::time::Duration::from_millis(50));
        now.fetch_sub(1, Ordering::SeqCst);
        match threads.or(default) {
            Some(t) => (true, format!(r#"{{"ok":true,"threads":{t}}}"#)),
            None => (true, r#"{"ok":true}"#.to_string()),
        }
    };
    let (status, detail) =
        run_all_scheduled(&repo.path, &held, false, tier, &built, &run, 14).unwrap();
    let seen = seen.into_inner().unwrap();
    (status, detail, seen, peak.into_inner())
}

#[test]
fn the_step_tier_runs_three_at_a_time_on_four_threads_and_records_it() {
    let (status, detail, seen, peak) = scheduled(Tier::Step);
    assert_eq!(status, Status::Pass, "{detail}");
    assert_eq!(seen, vec![Some(4); 5]);
    assert!(peak > 1 && peak <= 3, "{peak}");
    assert!(
        detail.starts_with("step tier, 3 at a time, 4 threads each: "),
        "{detail}"
    );
}

#[test]
fn the_full_tier_runs_sequentially_on_the_true_default_pool_and_records_it() {
    let (status, detail, seen, peak) = scheduled(Tier::Full);
    assert_eq!(status, Status::Pass, "{detail}");
    assert_eq!(
        seen,
        vec![None; 5],
        "no thread count is passed, so the default pool is used"
    );
    assert_eq!(peak, 1);
    assert!(
        detail.starts_with("full tier, one at a time, default pool (14 threads): "),
        "{detail}"
    );
}

#[test]
fn the_step_tier_splits_the_cores_by_the_real_scenario_count() {
    let (status, detail, seen, _) = scheduled_with(Tier::Step, 2, None);
    assert_eq!(status, Status::Pass, "{detail}");
    assert_eq!(seen, vec![Some(7); 2]);
    assert!(
        detail.starts_with("step tier, 2 at a time, 7 threads each: "),
        "{detail}"
    );
}

#[test]
fn the_full_tier_records_the_thread_count_the_subprocess_reports() {
    let (_, detail, _, _) = scheduled_with(Tier::Full, 5, Some(9));
    assert!(
        detail.starts_with("full tier, one at a time, default pool (9 threads): "),
        "{detail}"
    );
    let (_, detail, _, _) = scheduled_with(Tier::Full, 5, None);
    assert!(
        detail.starts_with("full tier, one at a time, default pool (threads unreported): "),
        "{detail}"
    );
}

#[test]
fn the_determinism_child_has_no_rayon_override_and_gets_the_thread_count() {
    let exe = Path::new("/x/target/release/xtask");
    let cmd = determinism_command(
        exe,
        Path::new("/x"),
        Path::new("/x/s.json"),
        "step",
        Some(4),
    );
    let removed: Vec<String> = cmd
        .get_envs()
        .filter(|(_, v)| v.is_none())
        .map(|(k, _)| k.to_string_lossy().into_owned())
        .collect();
    assert!(
        removed.iter().any(|k| k == "RAYON_NUM_THREADS"),
        "{removed:?}"
    );
    let args: Vec<String> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        args,
        [
            "determinism",
            "--scenario",
            "/x/s.json",
            "--tier",
            "step",
            "--threads",
            "4"
        ]
    );
    let none = determinism_command(exe, Path::new("/x"), Path::new("/x/s.json"), "full", None);
    assert!(!none.get_args().any(|a| a == "--threads"));
}

/// The real subprocess on one small scenario: its JSON line, with `RAYON_NUM_THREADS` set to `env_threads`.
fn subprocess(threads: Option<usize>, env_threads: &str) -> serde_json::Value {
    let repo = checkout();
    let path = repo.path.join("scenarios/a.json");
    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_xtask"));
    cmd.args(["determinism", "--scenario"])
        .arg(&path)
        .args(["--tier", "step"]);
    if let Some(n) = threads {
        cmd.args(["--threads", &n.to_string()]);
    }
    let out = cmd.env("RAYON_NUM_THREADS", env_threads).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let line = text
        .lines()
        .rev()
        .find(|l| l.starts_with('{'))
        .unwrap_or("{}");
    serde_json::from_str(line).unwrap()
}

#[test]
fn the_subprocess_reports_the_pool_it_really_ran_on() {
    let given = subprocess(Some(5), "6");
    assert_eq!(given["ok"], true, "{given}");
    assert_eq!(given["threads"], 5, "{given}");
    let default = subprocess(None, "6");
    assert_eq!(default["ok"], true, "{default}");
    assert_eq!(
        default["threads"], 6,
        "the global pool, sized by RAYON_NUM_THREADS here"
    );
}
