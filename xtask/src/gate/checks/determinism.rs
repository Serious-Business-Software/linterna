use super::red_green::cargo;
use crate::gate::git::{git, worktree};
use crate::gate::report::{Report, Status, Tier};
use anyhow::{Context, Result};
use fixed::StateHash;
use sim::seek::Timeline;
use sim::{CpuSim, Scenario, Simulator, Threads, run};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Builds a fresh simulator for the scenario; called once per run, so a test can make later instances differ.
pub type Make<'a> = &'a (dyn Fn(Threads) -> Box<dyn Simulator> + Sync);

/// Step tier: 300 ticks, or 60 above 100,000 enemies (the 1M scenarios take minutes per 300); full tier: all.
pub fn ticks_for(s: &Scenario, tier: Tier) -> u32 {
    match tier {
        Tier::Step if s.capacity > 100_000 => s.ticks.min(60),
        Tier::Step => s.ticks.min(300),
        Tier::Full => s.ticks,
    }
}

fn mismatch(name: &str, what: &str, want: &[StateHash], got: &[StateHash]) -> Result<(), String> {
    match replay::first_divergence(want, got) {
        None => Ok(()),
        Some(t) => Err(format!(
            "{name}: {what} diverged from single run 1 at tick {t} (first_divergence {t}): expected {}, got {}",
            want.get(t as usize).map_or("none".into(), |h| h.to_hex()),
            got.get(t as usize).map_or("none".into(), |h| h.to_hex()),
        )),
    }
}

/// Runs the scenario's determinism comparisons with simulators from `make`: single twice, multi on the
/// default pool and on a 3-thread pool, a recorded replay verified on a fresh simulator, and seeks.
pub fn determinism_with(json: &str, tier: Tier, make: Make) -> Result<(), String> {
    let scenario = sim::load_scenario(json).map_err(|e| e.to_string())?;
    let name = scenario.name.clone();
    scenario.validate().map_err(|e| format!("{name}: {e}"))?;
    let ticks = ticks_for(&scenario, tier);
    let s = &scenario;
    let recorded = replay::record(s, &mut *make(Threads::Single), ticks);
    let text = serde_json::to_string(&recorded).map_err(|e| e.to_string())?;
    let loaded = replay::load_replay(&text).map_err(|e| format!("{name}: replay {e}"))?;
    let want: Vec<StateHash> = recorded
        .hashes
        .iter()
        .map(|h| StateHash::from_hex(h).ok_or("bad recorded hash"))
        .collect::<Result<_, _>>()?;
    // Run 2, with snapshots every half run, so the seeks below reuse it.
    let mut single = make(Threads::Single);
    let mut timeline = Timeline::new(&*single, (ticks / 2).max(1));
    let mut got = Vec::new();
    for _ in 0..ticks {
        got.push(single.tick(s.input_at(single.tick_index())));
        timeline.record(&*single);
    }
    mismatch(&name, "single run 2", &want, &got)?;
    for (what, threads) in [
        ("multi (default pool)", None),
        ("multi (3 threads)", Some(3)),
    ] {
        let mut got = Vec::new();
        let mut go = || got = run(&mut *make(Threads::Multi), s, ticks);
        match threads {
            Some(n) => sim::cpu::with_thread_count(n, go),
            None => go(),
        }
        mismatch(&name, what, &want, &got)?;
    }
    match replay::verify(&loaded, &mut *make(Threads::Single)) {
        Ok(None) => {}
        Ok(Some(d)) => {
            return Err(format!(
                "{name}: replay diverged at tick {} (expected {}, got {})",
                d.tick, d.expected, d.actual
            ));
        }
        Err(e) => return Err(format!("{name}: replay could not be verified: {e:?}")),
    }
    for t in [ticks / 3, ticks / 2, ticks.saturating_sub(1)] {
        let Some(&expected) = t.checked_sub(1).and_then(|i| want.get(i as usize)) else {
            continue;
        };
        let actual = timeline
            .seek(&mut *single, s, None, t)
            .map_err(|e| format!("{name}: seek to {t}: {e:?}"))?;
        if actual != expected {
            return Err(format!(
                "{name}: seek to tick {t} diverged from single run 1 at tick {t}: expected {}, got {}",
                expected.to_hex(),
                actual.to_hex()
            ));
        }
    }
    Ok(())
}

/// `determinism_with` on the real CPU simulator.
pub fn determinism_for(json: &str, tier: Tier) -> Result<(), String> {
    let make = |threads| -> Box<dyn Simulator> {
        let s = sim::load_scenario(json).expect("scenario parsed already");
        Box::new(CpuSim::new(
            &s.validate().expect("scenario validated"),
            threads,
        ))
    };
    determinism_with(json, tier, &make)
}

/// The held-out directory: `$ENGINE_CORPUS/held-out`, default `~/engine-corpus/held-out`.
pub fn held_out_dir() -> PathBuf {
    let corpus = std::env::var_os("ENGINE_CORPUS")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join("engine-corpus")));
    corpus.unwrap_or_default().join("held-out")
}

pub(super) fn json_files(dir: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut files: Vec<PathBuf> = entries.map(|e| e.path()).collect();
    files.retain(|p| p.extension().is_some_and(|e| e == "json"));
    files.sort();
    files
}

/// What the hidden `determinism` subcommand does: one scenario file, one JSON line, success flag.
pub fn run_one(path: &Path, tier: Tier) -> bool {
    let started = Instant::now();
    let result = std::fs::read_to_string(path)
        .map_err(|e| format!("{}: {e}", path.display()))
        .and_then(|text| determinism_for(&text, tier));
    let seconds = started.elapsed().as_secs_f64();
    let line = match &result {
        Ok(()) => serde_json::json!({ "ok": true, "seconds": seconds }),
        Err(e) => serde_json::json!({ "ok": false, "seconds": seconds, "error": e }),
    };
    println!("{line}");
    result.is_ok()
}

fn in_tier(path: &Path, tier: Tier) -> Result<bool> {
    let text = std::fs::read_to_string(path)?;
    let s = sim::load_scenario(&text).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
    Ok(tier == Tier::Full || s.capacity <= 1_000_000)
}

/// A held-out failure as `diverged at tick <n> (<implementation>)` or a withheld notice; the subprocess line
/// is parsed and never echoed, since other errors can quote scenario parameters.
pub fn held_out_failure(name: &str, line: &str) -> String {
    let error = serde_json::from_str::<serde_json::Value>(line)
        .ok()
        .and_then(|v| v["error"].as_str().map(str::to_string))
        .unwrap_or_default();
    let (_, what) = error.split_once(": ").unwrap_or_default();
    let tick = error.rsplit_once("at tick ").and_then(|(_, t)| {
        let digits: String = t.chars().take_while(char::is_ascii_digit).collect();
        digits.parse::<u32>().ok()
    });
    match (what.split_once(" diverged"), tick) {
        (Some((implementation, _)), Some(t)) => {
            format!("{name}: diverged at tick {t} ({implementation})")
        }
        _ => format!("{name}: failed (details withheld for a held-out scenario)"),
    }
}

fn run_all(cw: &Path, frozen: bool, tier: Tier) -> Result<(Status, String)> {
    let held = held_out_dir();
    let mut notes = Vec::new();
    let mut files: Vec<(PathBuf, bool)> = json_files(&cw.join("scenarios"))
        .into_iter()
        .map(|p| (p, false))
        .collect();
    if held.is_dir() {
        files.extend(json_files(&held).into_iter().map(|p| (p, true)));
    } else if frozen {
        return Ok((
            Status::Fail,
            format!("held-out directory {} is missing", held.display()),
        ));
    } else {
        notes.push(format!(
            "note: held-out directory {} does not exist",
            held.display()
        ));
    }
    let tier_arg = if tier == Tier::Full { "full" } else { "step" };
    let (ok, out) = cargo(cw, &["build", "--release", "-p", "xtask"], None);
    if !ok {
        return Ok((Status::Fail, format!("building xtask failed:\n{out}")));
    }
    let mut failures = Vec::new();
    for (path, held_out) in files {
        let name = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        match in_tier(&path, tier) {
            Ok(true) => {}
            Ok(false) => continue,
            // A held-out file's parse error would quote its contents.
            Err(_) if held_out => {
                failures.push(format!("{name}: held-out scenario does not parse"));
                continue;
            }
            Err(e) => return Err(e),
        }
        let started = Instant::now();
        let path_arg = path.to_string_lossy();
        let args = [
            "run",
            "--release",
            "-q",
            "-p",
            "xtask",
            "--",
            "determinism",
            "--scenario",
            &path_arg,
            "--tier",
            tier_arg,
        ];
        let (ok, out) = cargo(cw, &args, None);
        let secs = started.elapsed().as_secs();
        if ok {
            notes.push(format!("{name} {secs}s"));
        } else {
            let line = out
                .lines()
                .rev()
                .find(|l| l.starts_with('{'))
                .unwrap_or(out.trim());
            failures.push(if held_out {
                held_out_failure(&name, line)
            } else {
                format!("{name}: {line}")
            });
        }
    }
    let detail = notes.join(", ");
    Ok(match failures.is_empty() {
        true => (Status::Pass, format!("{tier_arg} tier: {detail}")),
        false => (Status::Fail, format!("{}\n{detail}", failures.join("\n"))),
    })
}

pub fn check(report: &mut Report, repo: &Path, parent: &str, candidate: &str, tier: Tier) {
    // Whether the held-out directory is required comes from the parent, so a candidate cannot delete the baseline.
    let args = ["ls-tree", "--name-only", parent, "--", "docs/BASELINE.md"];
    let frozen = match git(repo, &args) {
        Ok(listed) => !listed.trim().is_empty(),
        Err(e) => return report.add("determinism", Status::Fail, &format!("{e:#}")),
    };
    let result = worktree(repo, candidate)
        .and_then(|cw| run_all(&cw, frozen, tier))
        .context("determinism");
    match result {
        Ok((status, detail)) => report.add("determinism", status, &detail),
        Err(e) => report.add("determinism", Status::Fail, &format!("{e:#}")),
    }
}
