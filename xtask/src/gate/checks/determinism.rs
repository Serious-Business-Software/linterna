use super::red_green::cargo;
use crate::gate::git::{git, worktree};
use crate::gate::report::{Report, Status, Tier};
use anyhow::{Context, Result};
use fixed::StateHash;
use sim::seek::Timeline;
use sim::{CpuSim, Scenario, Simulator, Threads, run};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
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

/// The `.json` files in `dir`, sorted; an unreadable directory is an error (the check fails closed).
pub(crate) fn json_files(dir: &Path) -> Result<Vec<PathBuf>> {
    let entries = std::fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))?;
    let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    files.retain(|p| p.extension().is_some_and(|e| e == "json"));
    files.sort();
    Ok(files)
}

/// What the hidden `determinism` subcommand does: one scenario file, one JSON line, success flag.
pub fn run_one(path: &Path, tier: Tier) -> bool {
    let (started, threads) = (Instant::now(), sim::cpu::current_threads());
    let result = std::fs::read_to_string(path)
        .map_err(|e| format!("{}: {e}", path.display()))
        .and_then(|text| determinism_for(&text, tier));
    let seconds = started.elapsed().as_secs_f64();
    let line = match &result {
        // The pool the multi-threaded passes ran on, so the gate records the real count.
        Ok(()) => serde_json::json!({ "ok": true, "seconds": seconds, "threads": threads }),
        Err(e) => {
            serde_json::json!({ "ok": false, "seconds": seconds, "threads": threads, "error": e })
        }
    };
    println!("{line}");
    result.is_ok()
}

/// `run_one` with every multi-threaded pass on a pool of exactly `threads` (the gate passes one, so concurrent
/// scenarios never share the default pool's size with the machine).
pub fn run_one_on(path: &Path, tier: Tier, threads: Option<usize>) -> bool {
    let Some(n) = threads else {
        return run_one(path, tier);
    };
    let mut ok = false;
    sim::cpu::with_thread_count(n, || ok = run_one(path, tier));
    ok
}

fn in_tier(path: &Path, tier: Tier) -> Result<bool> {
    let text = std::fs::read_to_string(path)?;
    let s = sim::load_scenario(&text).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
    Ok(tier == Tier::Full || s.capacity <= 1_000_000)
}

const LABELS: [&str; 5] = [
    "single run 2",
    "multi (default pool)",
    "multi (3 threads)",
    "replay",
    "seek",
];

/// A held-out failure as `diverged at tick <n> (<label>)` or a withheld notice. The subprocess line is parsed
/// and never echoed (other errors can quote scenario parameters), and the label comes from a fixed list.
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
    let label = LABELS.iter().find(|l| what.starts_with(**l));
    match (label, what.contains(" diverged"), tick) {
        (Some(label), true, Some(t)) => format!("{name}: diverged at tick {t} ({label})"),
        _ => format!("{name}: failed (details withheld for a held-out scenario)"),
    }
}

/// Runs one scenario file: success flag and the subprocess output.
pub type RunOne<'a> = &'a dyn Fn(&Path, &str) -> (bool, String);

/// Runs one scenario file on a fixed number of threads; shared by the concurrent workers.
pub type RunOneOn<'a> = &'a (dyn Fn(&Path, &str, usize) -> (bool, String) + Sync);

/// One scenario run: success flag, output and wall seconds.
type Ran = (bool, String, u64);

/// Runs every path (with the tier argument) and returns one result per path, in the same order, and how they ran
/// (for the report detail).
type Exec<'a> = &'a dyn Fn(&[PathBuf], &str) -> (Vec<Ran>, String);

fn timed(f: impl FnOnce() -> (bool, String)) -> Ran {
    let started = Instant::now();
    let (ok, out) = f();
    (ok, out, started.elapsed().as_secs())
}

/// How many scenarios run at once and how many threads each gets on `cores`: at most three jobs of at least four
/// threads (so the subprocess's own 3-thread pass stays distinct), never fewer than two threads.
pub fn jobs_for(cores: usize, files: usize) -> (usize, usize) {
    let jobs = files.min(cores / 4).clamp(1, 3);
    let threads = (cores / jobs).max(2);
    (jobs, if threads == 3 { 2 } else { threads })
}

/// The whole check for a candidate checkout `cw`, with the build and the per-scenario subprocess passed in so
/// tests need no cargo. Fails closed: an unreadable required directory, an empty held-out directory once
/// `frozen`, or no scenario running at all is a failure, as is a subprocess without an `"ok": true` line.
pub fn run_all_with(
    cw: &Path,
    held: &Path,
    frozen: bool,
    tier: Tier,
    build: &dyn Fn() -> (bool, String),
    run_one: RunOne,
) -> Result<(Status, String)> {
    let exec = |paths: &[PathBuf], tier_arg: &str| {
        let ran = paths.iter().map(|p| timed(|| run_one(p, tier_arg)));
        (ran.collect(), String::new())
    };
    run_all_core(cw, held, frozen, tier, build, &exec)
}

/// `run_all_with`, running up to `jobs` scenarios at once, each told to use exactly `threads` threads. Results are
/// reported in file order, exactly as the sequential run reports them.
#[allow(clippy::too_many_arguments)]
pub fn run_all_jobs(
    cw: &Path,
    held: &Path,
    frozen: bool,
    tier: Tier,
    build: &dyn Fn() -> (bool, String),
    run_one: RunOneOn,
    jobs: usize,
    threads: usize,
) -> Result<(Status, String)> {
    let exec = |paths: &[PathBuf], tier_arg: &str| {
        let how = format!(", {jobs} at a time, {threads} threads each");
        (concurrent(paths, tier_arg, run_one, jobs, threads), how)
    };
    run_all_core(cw, held, frozen, tier, build, &exec)
}

/// Runs `paths` with up to `jobs` at once, each on `threads` threads; one result per path, in order.
fn concurrent(
    paths: &[PathBuf],
    tier_arg: &str,
    run_one: RunOneOn,
    jobs: usize,
    threads: usize,
) -> Vec<Ran> {
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<Option<Ran>>> = Mutex::new(vec![None; paths.len()]);
    std::thread::scope(|scope| {
        for _ in 0..jobs.clamp(1, paths.len().max(1)) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::SeqCst);
                    let Some(p) = paths.get(i) else { break };
                    let ran = timed(|| run_one(p, tier_arg, threads));
                    results.lock().unwrap_or_else(|e| e.into_inner())[i] = Some(ran);
                }
            });
        }
    });
    let results = results.into_inner().unwrap_or_else(|e| e.into_inner());
    let missing = || (false, "scenario run did not finish".to_string(), 0);
    results
        .into_iter()
        .map(|r| r.unwrap_or_else(missing))
        .collect()
}

/// The `"threads"` a subprocess reported in its last JSON line.
fn reported_threads(out: &str) -> Option<u64> {
    let line = out.lines().rev().find(|l| l.starts_with('{'))?;
    serde_json::from_str::<serde_json::Value>(line).ok()?["threads"].as_u64()
}

/// Runs one scenario file, on exactly this many threads or (`None`) on the default pool.
pub type RunOneMaybe<'a> = &'a (dyn Fn(&Path, &str, Option<usize>) -> (bool, String) + Sync);

/// The check as the gate schedules it on `cores`. Step tier: concurrent, `jobs_for` decides how many at once and
/// the fixed thread count each is given. Full tier: one at a time on the true default pool (all cores, no thread
/// count passed), so the many-thread equivalence is still proven. The report detail records which.
pub fn run_all_scheduled(
    cw: &Path,
    held: &Path,
    frozen: bool,
    tier: Tier,
    build: &dyn Fn() -> (bool, String),
    run_one: RunOneMaybe,
    cores: usize,
) -> Result<(Status, String)> {
    let exec = |paths: &[PathBuf], tier_arg: &str| schedule(paths, tier_arg, tier, run_one, cores);
    run_all_core(cw, held, frozen, tier, build, &exec)
}

/// `run_all_scheduled` in two strict phases (the remote gate): every tuning scenario the scheduler runs, to
/// completion; then `between`, which must stop every process of the tuning runs' user; only then the held-out
/// scenarios. If `between` fails, no held-out run starts and each fails.
#[allow(clippy::too_many_arguments)]
pub fn run_all_phased(
    cw: &Path,
    held: &Path,
    frozen: bool,
    tier: Tier,
    build: &dyn Fn() -> (bool, String),
    run_one: RunOneMaybe,
    cores: usize,
    between: &(dyn Fn() -> bool + Sync),
) -> Result<(Status, String)> {
    let exec = |paths: &[PathBuf], tier_arg: &str| {
        let (tuning, later): (Vec<PathBuf>, Vec<PathBuf>) =
            paths.iter().cloned().partition(|p| !p.starts_with(held));
        let (mut ran, how) = schedule(&tuning, tier_arg, tier, run_one, cores);
        let stopped = "the tuning runs' processes could not be stopped".to_string();
        match between() {
            true => ran.extend(schedule(&later, tier_arg, tier, run_one, cores).0),
            false => ran.extend(later.iter().map(|_| (false, stopped.clone(), 0))),
        }
        (ran, how)
    };
    run_all_core(cw, held, frozen, tier, build, &exec)
}

/// Runs `paths` as the tier schedules them: one result per path, in order, and how they ran.
fn schedule(
    paths: &[PathBuf],
    tier_arg: &str,
    tier: Tier,
    run_one: RunOneMaybe,
    cores: usize,
) -> (Vec<Ran>, String) {
    if tier == Tier::Step {
        let (jobs, threads) = jobs_for(cores, paths.len());
        let on = |p: &Path, t: &str, n: usize| run_one(p, t, Some(n));
        let how = format!(", {jobs} at a time, {threads} threads each");
        return (concurrent(paths, tier_arg, &on, jobs, threads), how);
    }
    let ran: Vec<Ran> = paths
        .iter()
        .map(|p| timed(|| run_one(p, tier_arg, None)))
        .collect();
    let mut counts: Vec<String> = ran
        .iter()
        .filter_map(|r| reported_threads(&r.1))
        .map(|t| t.to_string())
        .collect();
    counts.sort();
    counts.dedup();
    let pool = match counts.is_empty() {
        true => "threads unreported".to_string(),
        false => format!("{} threads", counts.join("/")),
    };
    (ran, format!(", one at a time, default pool ({pool})"))
}

fn run_all_core(
    cw: &Path,
    held: &Path,
    frozen: bool,
    tier: Tier,
    build: &dyn Fn() -> (bool, String),
    exec: Exec,
) -> Result<(Status, String)> {
    let mut notes = Vec::new();
    let mut files: Vec<(PathBuf, bool)> = json_files(&cw.join("scenarios"))?
        .into_iter()
        .map(|p| (p, false))
        .collect();
    if held.is_dir() {
        let held_files = json_files(held)?;
        if frozen && held_files.is_empty() {
            return Ok((Status::Fail, "held-out directory is empty".to_string()));
        }
        files.extend(held_files.into_iter().map(|p| (p, true)));
    } else if frozen {
        let detail = format!("held-out directory {} is missing", held.display());
        return Ok((Status::Fail, detail));
    } else {
        let note = format!("note: held-out directory {} does not exist", held.display());
        notes.push(note);
    }
    let tier_arg = if tier == Tier::Full { "full" } else { "step" };
    let (ok, out) = build();
    if !ok {
        return Ok((Status::Fail, format!("building xtask failed:\n{out}")));
    }
    let (mut failures, mut run) = (Vec::new(), Vec::new());
    for (path, held_out) in files {
        let name = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        match in_tier(&path, tier) {
            Ok(true) => run.push((path, name, held_out)),
            Ok(false) => {}
            // A held-out file's parse error would quote its contents.
            Err(_) if held_out => {
                failures.push(format!("{name}: held-out scenario does not parse"))
            }
            Err(e) => return Err(e),
        }
    }
    let paths: Vec<PathBuf> = run.iter().map(|r| r.0.clone()).collect();
    let (results, how) = exec(&paths, tier_arg);
    for ((_, name, held_out), (ok, out, secs)) in run.iter().zip(results) {
        let line = out
            .lines()
            .rev()
            .find(|l| l.starts_with('{'))
            .unwrap_or(out.trim());
        let passed =
            ok && serde_json::from_str::<serde_json::Value>(line).is_ok_and(|v| v["ok"] == true);
        if passed {
            notes.push(format!("{name} {secs}s"));
        } else if *held_out {
            failures.push(held_out_failure(name, line));
        } else {
            failures.push(format!("{name}: {line}"));
        }
    }
    if run.is_empty() && failures.is_empty() {
        failures.push("no scenarios ran".to_string());
    }
    let detail = notes.join(", ");
    Ok(match failures.is_empty() {
        true => (Status::Pass, format!("{tier_arg} tier{how}: {detail}")),
        false => (Status::Fail, format!("{}\n{detail}", failures.join("\n"))),
    })
}

/// The subprocess for one scenario: the candidate's `exe` in its checkout `cw`, with the scrubbed environment and no
/// `CARGO_TARGET_DIR` or `RAYON_NUM_THREADS` (which would resize the "default pool"), told `threads` when given.
pub fn determinism_command(
    exe: &Path,
    cw: &Path,
    path: &Path,
    tier_arg: &str,
    threads: Option<usize>,
) -> std::process::Command {
    let mut cmd = std::process::Command::new(exe);
    crate::gate::env::scrub(&mut cmd);
    cmd.current_dir(cw)
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("RAYON_NUM_THREADS");
    cmd.arg("determinism").arg("--scenario").arg(path);
    cmd.args(["--tier", tier_arg]);
    if let Some(n) = threads {
        cmd.args(["--threads", &n.to_string()]);
    }
    cmd
}

/// The candidate's own release xtask, built in its checkout, runs each scenario directly (so concurrent runs never
/// queue on cargo's lock), scheduled by tier (`run_all_scheduled`).
fn run_all(cw: &Path, frozen: bool, tier: Tier) -> Result<(Status, String)> {
    let build = || cargo(cw, &["build", "--release", "-p", "xtask"], None);
    let exe = cw.join("target/release/xtask");
    let held = held_out_dir();
    let held_id = crate::gate::env::held_identity_from_env().ok().flatten();
    let run_one = |path: &Path, tier_arg: &str, threads: Option<usize>| {
        let mut cmd = determinism_command(&exe, cw, path, tier_arg, threads);
        // Only a held-out run may read the held-out directory (its output is reduced to a tick and a label).
        let mut private = None;
        if let (Some((uid, gid)), true) = (held_id, path.starts_with(&held)) {
            std::os::unix::process::CommandExt::uid(&mut cmd, uid);
            std::os::unix::process::CommandExt::gid(&mut cmd, gid);
            // A private, empty TMPDIR (every held-out process is killed once the held-out phase ends).
            let n = HELD_RUNS.fetch_add(1, Ordering::SeqCst);
            let tmp = std::env::temp_dir().join(format!("held-{}-{n}", std::process::id()));
            let made = std::fs::DirBuilder::new().create(&tmp).and_then(|()| {
                std::os::unix::fs::chown(&tmp, Some(uid), Some(gid))?;
                std::fs::set_permissions(&tmp, std::os::unix::fs::PermissionsExt::from_mode(0o700))
            });
            if made.is_err() {
                return (false, "a private TMPDIR could not be made".to_string());
            }
            cmd.env("TMPDIR", &tmp);
            private = Some(tmp);
        }
        let output = cmd.output();
        if let Some(tmp) = private {
            let _ = std::fs::remove_dir_all(tmp);
        }
        match output {
            Ok(o) => (
                o.status.success(),
                String::from_utf8_lossy(&o.stdout).into_owned(),
            ),
            Err(e) => (false, format!("{}: {e}", exe.display())),
        }
    };
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let result = match held_id {
        // Remote: every tuning run to completion, every unprivileged process stopped, then the held-out runs.
        Some(_) => {
            let between = crate::gate::env::reap_and_confirm;
            run_all_phased(cw, &held, frozen, tier, &build, &run_one, cores, &between)
        }
        None => run_all_scheduled(cw, &held, frozen, tier, &build, &run_one, cores),
    };
    crate::gate::env::reap_children();
    crate::gate::env::wipe_shared_tmp();
    result
}

static HELD_RUNS: AtomicUsize = AtomicUsize::new(0);

/// Paths that cannot change the horde determinism check, which exercises only `fixed`, `sim` and `replay` (the game
/// crates have their own determinism tests). Everything else, all of `xtask/` included, runs it.
const SAFE_DIRS: [&str; 6] = [
    "docs/",
    "crates/render/",
    "crates/app/",
    "crates/game/",
    "crates/pong/",
    "crates/web/",
];

/// Why the step tier may skip determinism, or `None` when it must run. It skips only when every changed path is on the
/// safe list (`SAFE_DIRS` or a `*.md` file at the root, compared exactly); the full tier, a change list that cannot be
/// computed or is empty, and any path with a non-ASCII or control byte run it. Fails closed. The `static` check keeps
/// every `include_str!`/`include_bytes!` of the determinism crates inside their own directories, so no safe path can be
/// a compiled input of them.
pub fn skip_reason(repo: &Path, parent: &str, candidate: &str, tier: Tier) -> Option<String> {
    if tier == Tier::Full {
        return None;
    }
    let args = [
        "diff",
        "--name-only",
        "-z",
        "--no-renames",
        parent,
        candidate,
    ];
    let listed = crate::gate::git::git_bytes(repo, &args).ok()?;
    // A non-ASCII or control byte (quoting, a newline in a name) fails closed.
    if !listed.is_ascii() || listed.iter().any(|&b| b != 0 && b.is_ascii_control()) {
        return None;
    }
    let listed = String::from_utf8(listed).ok()?;
    let paths: Vec<&str> = listed.split('\0').filter(|p| !p.is_empty()).collect();
    let root_md = |p: &str| p.ends_with(".md") && !p.contains('/');
    // A manifest, lockfile, toolchain file or cargo config anywhere can change the shared resolve or the compiler,
    // even inside a safe crate (no gate cargo call uses `--locked`), so none of them is safe.
    let build_input = |p: &str| {
        let lower = p.to_ascii_lowercase();
        let last = lower.rsplit('/').next().unwrap_or_default();
        let names = [
            "cargo.toml",
            "cargo.lock",
            "rust-toolchain",
            "rust-toolchain.toml",
        ];
        names.contains(&last) || lower.split('/').any(|s| s == ".cargo")
    };
    let safe =
        |p: &&str| !build_input(p) && (root_md(p) || SAFE_DIRS.iter().any(|d| p.starts_with(d)));
    if paths.is_empty() || !paths.iter().all(safe) {
        return None;
    }
    Some(format!(
        "SKIP (no simulation inputs changed; every changed path is docs, root markdown or a game crate: {})",
        paths.join(", ")
    ))
}

pub fn check(report: &mut Report, repo: &Path, parent: &str, candidate: &str, tier: Tier) {
    if let Some(why) = skip_reason(repo, parent, candidate, tier) {
        return report.add("determinism", Status::Skip, &why);
    }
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
