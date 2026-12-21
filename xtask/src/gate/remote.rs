//! Running the whole gate on Modal (F-48): the mode, the call, the returned result and the cross-platform proof.

use super::GateArgs;
use super::checks::determinism::{held_out_dir, json_files};
use super::git::{git, git_bytes};
use super::report::{Report, Status, Tier};
use anyhow::Context;
use fixed::StateHash;
use serde_json::{Value, json};
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Where a gate runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// On this machine; `forced` when `--local` overrode the config.
    Local { forced: bool },
    /// In a Modal container.
    Remote,
}

/// Configured remote backend in `xtask/gate.toml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    Local,
    Gogate,
    Modal,
}

/// Whether `xtask/gate.toml` selects Modal. Only blank lines, `#` comments and one `ENGINE_GATE_REMOTE = "<v>"`
/// line with `<v>` either `modal` or `local` are accepted; anything else is an error (the file is protected, and a
/// typo must not silently pick a mode).
/// The wasm-bindgen version a candidate's Cargo.lock names, checked before it is sent to the Modal image build,
/// where it reaches root shell commands. Empty means the lock has none (the app's default applies); anything else
/// must be exactly `MAJOR.MINOR.PATCH` in digits, or the run fails closed.
pub fn checked_bindgen_version(raw: &str) -> Result<String, String> {
    let ok = !raw.is_empty()
        && raw.split('.').count() == 3
        && raw
            .split('.')
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    if ok || raw.is_empty() {
        Ok(raw.to_string())
    } else {
        Err(format!(
            "refusing the wasm-bindgen version {raw:?} from Cargo.lock: it must look like 0.2.130"
        ))
    }
}

/// Parses `ENGINE_GATE_REMOTE` from `xtask/gate.toml`: `"gogate"`, `"local"`, or `"modal"`.
pub fn parse_backend(text: &str) -> Result<Backend, String> {
    let mut found = None;
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(format!("xtask/gate.toml: not `KEY = \"value\"`: {line}"));
        };
        if key.trim() != "ENGINE_GATE_REMOTE" || found.is_some() {
            return Err(format!("xtask/gate.toml: unknown or repeated key: {line}"));
        }
        found = Some(match value.trim() {
            "\"gogate\"" => Backend::Gogate,
            "\"modal\"" => Backend::Modal,
            "\"local\"" => Backend::Local,
            _ => {
                return Err(format!(
                    "xtask/gate.toml: value must be \"gogate\", \"local\" or \"modal\": {line}"
                ));
            }
        });
    }
    Ok(found.unwrap_or(Backend::Local))
}

pub fn parse_config(text: &str) -> Result<bool, String> {
    parse_backend(text).map(|b| b != Backend::Local)
}

/// Resolves the backend from `--remote`, `--local`, and `xtask/gate.toml`; Modal fails closed.
pub fn resolve_backend(remote: bool, local: bool, config: Option<&str>) -> Result<Backend, String> {
    let cfg = config
        .map(parse_backend)
        .transpose()?
        .unwrap_or(Backend::Local);
    match (remote, local, cfg) {
        (true, true, _) => Err("--remote and --local cannot both be given".into()),
        (_, true, _) => Ok(Backend::Local),
        (_, false, Backend::Modal) => {
            Err("Modal is disabled; use ENGINE_GATE_REMOTE = \"gogate\" or --local".into())
        }
        (true, false, _) => Ok(Backend::Gogate),
        (false, false, b) => Ok(b),
    }
}

/// The mode from `--remote`, `--local` and the config text (`None` when the file does not exist). A bad config is
/// an error even with `--local`.
pub fn mode(remote: bool, local: bool, config: Option<&str>) -> Result<Mode, String> {
    let configured = config.map(parse_config).transpose()?.unwrap_or(false);
    match (remote, local) {
        (true, true) => Err("--remote and --local cannot both be given".into()),
        (_, true) => Ok(Mode::Local { forced: true }),
        (true, _) => Ok(Mode::Remote),
        _ if configured => Ok(Mode::Remote),
        _ => Ok(Mode::Local { forced: false }),
    }
}

/// The mode as recorded in the report's `env` row.
pub fn mode_note(mode: Mode) -> String {
    match mode {
        Mode::Local { forced: true } => "mode: local (forced by --local)".into(),
        Mode::Local { forced: false } => "mode: local".into(),
        Mode::Remote => "mode: remote (gogate)".into(),
    }
}

/// What a Modal run returned: the container gate's rows and timings, the Linux hashes of the cross-platform
/// scenario (or why there are none) and a one-line note on where it ran.
#[derive(Debug)]
pub struct RemoteRun {
    pub rows: Vec<(String, Status, String)>,
    pub timings: Vec<(String, f64)>,
    pub xp: Result<Vec<String>, String>,
    pub info: String,
}

fn status_of(text: &str) -> Option<Status> {
    match text {
        "PASS" => Some(Status::Pass),
        "FAIL" => Some(Status::Fail),
        "SKIP" => Some(Status::Skip),
        _ => None,
    }
}

/// Parses the remote result JSON. A `{"error": ..}` result, a missing or mistyped field, an unknown status, no rows
/// or a malformed hash is an error; the gate then fails closed.
pub fn parse_result(text: &str) -> Result<RemoteRun, String> {
    let malformed = |what: &str| format!("malformed remote result: {what}");
    let v: Value = serde_json::from_str(text).map_err(|e| malformed(&e.to_string()))?;
    if let Some(e) = v.get("error") {
        return Err(format!(
            "remote gate failed: {}",
            sanitize(e.as_str().unwrap_or("unknown error"))
        ));
    }
    let list = |key: &str| {
        v.get(key)
            .and_then(Value::as_array)
            .ok_or_else(|| malformed(key))
    };
    let mut rows = Vec::new();
    for r in list("rows")? {
        let cell = |i: usize| r.get(i).and_then(Value::as_str);
        match (
            cell(0),
            cell(1).and_then(status_of),
            cell(2),
            r.as_array().map(Vec::len),
        ) {
            (Some(c), Some(s), Some(d), Some(3)) if !c.is_empty() => {
                rows.push((c.into(), s, d.into()))
            }
            _ => return Err(malformed(&format!("row {r}"))),
        }
    }
    let mut timings = Vec::new();
    for t in list("timings")? {
        match (
            t.get(0).and_then(Value::as_str),
            t.get(1).and_then(Value::as_f64),
        ) {
            (Some(name), Some(secs)) => timings.push((name.to_string(), secs)),
            _ => return Err(malformed(&format!("timing {t}"))),
        }
    }
    let xp = match (
        v["xp"].get("hashes").and_then(Value::as_array),
        v["xp"]["error"].as_str(),
    ) {
        (Some(h), None) => {
            let h: Option<Vec<String>> = h.iter().map(|x| x.as_str().map(String::from)).collect();
            match h {
                Some(h) if h.iter().all(|x| StateHash::from_hex(x).is_some()) => Ok(h),
                _ => return Err(malformed("xp hashes")),
            }
        }
        (None, Some(e)) => Err(sanitize(e)),
        _ => return Err(malformed("xp")),
    };
    let info = v
        .get("info")
        .and_then(Value::as_str)
        .ok_or_else(|| malformed("info"))?;
    if rows.is_empty() {
        return Err(malformed("no rows"));
    }
    Ok(RemoteRun {
        rows,
        timings,
        xp,
        info: info.into(),
    })
}

/// Linux (`remote`) against macOS (`local`) hashes of one scenario, bit for bit.
pub fn cross_platform(remote: &[String], local: &[String]) -> Result<(), String> {
    let parse = |h: &[String]| {
        h.iter()
            .map(|x| StateHash::from_hex(x))
            .collect::<Option<Vec<_>>>()
    };
    let (Some(a), Some(b)) = (parse(remote), parse(local)) else {
        return Err("cross-platform: malformed hash".into());
    };
    if a.is_empty() || b.is_empty() {
        return Err("cross-platform: no hashes to compare".into());
    }
    match replay::first_divergence(&a, &b) {
        None => Ok(()),
        Some(t) => Err(format!("cross-platform divergence at tick {t}")),
    }
}

const IDENTITY: [&str; 3] = ["env", "parent", "clean"];

/// Adds the remote result to `report`, which holds the local `env`, `parent` and `clean` rows. `checks` is the
/// registry (id, active). Identity rows merge (either side failing fails it); every other row is the container's,
/// in its order, with `determinism` also requiring the Linux and macOS hashes to match. A remote error, or a result
/// missing an active check, fails every active check with the reason, keeping the local report's shape.
pub fn merge(
    report: &mut Report,
    remote: Result<RemoteRun, String>,
    local_xp: Result<Vec<String>, String>,
    checks: &[(String, bool)],
) {
    let remote = remote.and_then(|run| {
        let missing = checks
            .iter()
            .find(|(id, on)| *on && !run.rows.iter().any(|r| &r.0 == id));
        match missing {
            Some((id, _)) => Err(format!("malformed remote result: no {id} row")),
            None => Ok(run),
        }
    });
    let run = match remote {
        Ok(run) => run,
        Err(e) => {
            for (id, on) in checks.iter().filter(|c| !IDENTITY.contains(&c.0.as_str())) {
                let (status, detail) = match on {
                    true => (Status::Fail, format!("remote: {e}")),
                    false => (Status::Skip, "SKIP (inactive)".into()),
                };
                report.rows.push((id.clone(), status, detail));
            }
            return;
        }
    };
    for (check, status, detail) in run.rows {
        if let Some(local) = report
            .rows
            .iter_mut()
            .find(|r| r.0 == check && IDENTITY.contains(&check.as_str()))
        {
            if status == Status::Fail {
                local.1 = Status::Fail;
            }
            local.2 = format!("{}; remote: {detail}", local.2);
            continue;
        }
        let (status, detail) = match check.as_str() {
            "determinism" => with_cross_platform(status, detail, &run.xp, &local_xp),
            _ => (status, detail),
        };
        report.rows.push((check, status, detail));
    }
    if let Some(env) = report.rows.iter_mut().find(|r| r.0 == "env") {
        env.2 = format!("{}; remote: {}", env.2, run.info);
    }
    let lock = |n: &str| n.starts_with("lock wait");
    report
        .timings
        .extend(run.timings.into_iter().filter(|t| !lock(&t.0)));
}

fn with_cross_platform(
    status: Status,
    detail: String,
    remote: &Result<Vec<String>, String>,
    local: &Result<Vec<String>, String>,
) -> (Status, String) {
    let compared = match (remote, local) {
        (Ok(r), Ok(l)) => cross_platform(r, l).map(|()| r.len()),
        (Err(e), _) => Err(format!("cross-platform check failed on Linux: {e}")),
        (_, Err(e)) => Err(format!("cross-platform check failed on macOS: {e}")),
    };
    match compared {
        Ok(n) => (
            status,
            format!("{detail}; cross-platform: {n} hashes bit-identical on Linux and macOS"),
        ),
        Err(e) => (Status::Fail, format!("{e}\n{detail}")),
    }
}

/// How long a remote gate may take, from starting `modal` to its result.
pub const TIMEOUT: Duration = Duration::from_secs(65 * 60);

/// One `modal run` of the gate app: `stdin` is the payload, `env` extra variables for the CLI, `path` the `PATH`
/// it is looked up and run with (`None` inherits).
pub struct ModalCall {
    pub app: PathBuf,
    pub stdin: Vec<u8>,
    pub env: Vec<(String, String)>,
    pub timeout: Duration,
    pub path: Option<OsString>,
}

/// Echoes each line of `from` and keeps the last 20 (for classifying a failure).
fn tee(
    from: impl Read + Send + 'static,
    tail: Arc<Mutex<Vec<String>>>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        for line in BufReader::new(from).lines().map_while(Result::ok) {
            println!("{line}");
            let mut t = tail.lock().unwrap_or_else(|e| e.into_inner());
            t.push(line);
            let excess = t.len().saturating_sub(20);
            t.drain(..excess);
        }
    })
}

/// Why a failed `modal` exited, from its last output lines.
fn classify(code: Option<i32>, tail: &[String]) -> String {
    let last = tail
        .iter()
        .rev()
        .find(|l| !l.trim().is_empty())
        .map_or("", |l| l.trim());
    let text = tail.join("\n").to_ascii_lowercase();
    if text.contains("image build") {
        format!("Modal image build failed: {last}")
    } else if text.contains("token") || text.contains("authenticat") {
        format!("modal is not authenticated (run `modal token new`): {last}")
    } else {
        format!(
            "modal exited with status {}: {last}",
            code.map_or("signal".into(), |c| c.to_string())
        )
    }
}

/// Runs `modal run -q -w <result> <app>::main` with the payload on stdin, echoing its output, and returns the parsed
/// result. Fails closed: a missing CLI, missing auth, an image build failure, any other non-zero exit, the timeout
/// (modal is interrupted, then killed) and a missing or malformed result are all errors with the reason.
pub fn invoke(call: &ModalCall) -> Result<RemoteRun, String> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let out = std::env::temp_dir().join(format!(
        "linterna-judge-{}-{nanos}.json",
        std::process::id()
    ));
    let mut cmd = Command::new("modal");
    cmd.args(["run", "-q", "-w"])
        .arg(&out)
        .arg(format!("{}::main", call.app.display()));
    cmd.envs(call.env.iter().map(|(k, v)| (k, v)));
    if let Some(p) = &call.path {
        cmd.env("PATH", p);
    }
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let spawned = spawn_retrying_busy(&mut cmd, 20, std::time::Duration::from_millis(50));
    let mut child = match spawned {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err("the modal CLI is not installed or not on PATH".into());
        }
        Err(e) => return Err(format!("could not start modal: {e}")),
    };
    let tail = Arc::new(Mutex::new(Vec::new()));
    let readers = [
        child.stdout.take().map(|s| tee(s, tail.clone())),
        child.stderr.take().map(|s| tee(s, tail.clone())),
    ];
    if let Some(mut stdin) = child.stdin.take() {
        let payload = call.stdin.clone();
        std::thread::spawn(move || drop(stdin.write_all(&payload)));
    }
    let deadline = Instant::now() + call.timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(100)),
            Ok(None) => {
                // Interrupt first so modal stops its app, then kill this child (its own pid, never a name search).
                let _ = Command::new("kill")
                    .args(["-INT", &child.id().to_string()])
                    .status();
                let grace = Instant::now() + call.timeout.min(Duration::from_secs(20));
                while Instant::now() < grace && matches!(child.try_wait(), Ok(None)) {
                    std::thread::sleep(Duration::from_millis(100));
                }
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_file(&out);
                return Err(format!(
                    "remote gate timed out after {} s",
                    call.timeout.as_secs()
                ));
            }
            Err(e) => return Err(format!("waiting for modal: {e}")),
        }
    };
    readers.into_iter().flatten().for_each(|r| drop(r.join()));
    let text = std::fs::read_to_string(&out);
    let _ = std::fs::remove_file(&out);
    if !status.success() {
        return Err(classify(
            status.code(),
            &tail.lock().unwrap_or_else(|e| e.into_inner()),
        ));
    }
    parse_result(&text.map_err(|_| "malformed remote result: modal wrote no result".to_string())?)
}

/// What is shipped on `modal`'s stdin: one JSON header line (the gate, parent and candidate shas, the gate flags and
/// the held-out scenarios by file name), then a git bundle of everything reachable from the three commits. Temporary
/// refs under `refs/linterna-remote/` name them for the bundle and are always deleted.
pub fn payload(
    repo: &Path,
    gate: &str,
    parent: &str,
    candidate: &str,
    args: &[String],
    held: &Path,
) -> Result<Vec<u8>, String> {
    let mut held_out = serde_json::Map::new();
    if held.is_dir() {
        for file in json_files(held).map_err(|e| format!("{e:#}"))? {
            let name = file
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let text = std::fs::read_to_string(&file)
                .map_err(|_| format!("held-out {name} is unreadable"))?;
            held_out.insert(name, Value::String(text));
        }
    }
    let header = serde_json::json!({
        "gate": gate, "parent": parent, "candidate": candidate, "args": args, "held_out": held_out,
    });
    let id = format!("refs/linterna-remote/{}-{}", std::process::id(), nanos());
    let file = std::env::temp_dir().join(format!(
        "linterna-judge-{}-{}.bundle",
        std::process::id(),
        nanos()
    ));
    let refs = [("gate", gate), ("parent", parent), ("candidate", candidate)]
        .map(|(n, sha)| (format!("{id}/{n}"), sha));
    let made = (|| -> anyhow::Result<Vec<u8>> {
        for (name, sha) in &refs {
            git(repo, &["update-ref", name, sha])?;
        }
        let mut args = vec![
            "bundle".to_string(),
            "create".into(),
            file.to_string_lossy().into_owned(),
        ];
        args.extend(refs.iter().map(|r| r.0.clone()));
        git(repo, &args.iter().map(String::as_str).collect::<Vec<_>>())?;
        Ok(std::fs::read(&file)?)
    })();
    for (name, _) in &refs {
        let _ = git(repo, &["update-ref", "-d", name]);
    }
    let _ = std::fs::remove_file(&file);
    let mut out = serde_json::to_vec(&header).map_err(|e| e.to_string())?;
    out.push(b'\n');
    out.extend(made.map_err(|e| format!("bundling the commits: {e:#}"))?);
    Ok(out)
}

fn nanos() -> u128 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    now.map_or(0, |d| d.as_nanos())
}

/// The candidate's cross-platform hashes on this machine, for its smallest tuning scenario (by capacity, then name): its tree is exported (`git archive`, fresh mtimes) into
/// `work`, the runner `xtask/modal/xp_hashes.rs` is built in release against its `sim` with its `Cargo.lock` and
/// toolchain pin, and run single-threaded for the tier's tick count. `work` is removed afterwards.
pub fn xp_hashes(
    repo: &Path,
    candidate: &str,
    tier: Tier,
    work: &Path,
) -> Result<Vec<String>, String> {
    let _ = std::fs::remove_dir_all(work);
    let result = xp_in(repo, candidate, tier, work).map_err(|e| sanitize(&format!("{e:#}")));
    let _ = std::fs::remove_dir_all(work);
    result
}

fn xp_in(repo: &Path, candidate: &str, tier: Tier, work: &Path) -> anyhow::Result<Vec<String>> {
    let (src, runner) = (work.join("src"), work.join("runner"));
    std::fs::create_dir_all(runner.join("src"))?;
    std::fs::create_dir_all(&src)?;
    let tar = work.join("tree.tar");
    git(
        repo,
        &[
            "archive",
            "--format=tar",
            "-o",
            &tar.to_string_lossy(),
            candidate,
        ],
    )?;
    run(
        Command::new("tar")
            .arg("-xmf")
            .arg(&tar)
            .arg("-C")
            .arg(&src),
        "xp extract",
    )?;
    let mut smallest: Option<(u32, PathBuf, sim::Scenario)> = None;
    for file in json_files(&src.join("scenarios"))? {
        let text = std::fs::read_to_string(&file)?;
        let s =
            sim::load_scenario(&text).map_err(|e| anyhow::anyhow!("{}: {e}", file.display()))?;
        if smallest.as_ref().is_none_or(|b| s.capacity < b.0) {
            smallest = Some((s.capacity, file, s));
        }
    }
    let (_, scenario, parsed) = smallest.context("the candidate has no tuning scenario")?;
    let ticks = super::checks::determinism::ticks_for(&parsed, tier);
    let manifest = "[package]\nname = \"xp-hashes\"\nversion = \"0.0.0\"\nedition = \"2024\"\npublish = false\n\n[workspace]\n\n[dependencies]\nsim = { path = \"../src/crates/sim\" }\n";
    std::fs::write(runner.join("Cargo.toml"), manifest)?;
    std::fs::write(
        runner.join("src/main.rs"),
        include_str!("../../modal/xp_hashes.rs"),
    )?;
    for name in ["Cargo.lock", "rust-toolchain.toml"] {
        std::fs::copy(src.join(name), runner.join(name))?;
    }
    let mut build = Command::new("cargo");
    crate::gate::env::scrub(&mut build);
    build
        .current_dir(&runner)
        .args(["build", "--release", "-q"])
        .env("CARGO_TARGET_DIR", runner.join("target"));
    run(&mut build, "xp build")?;
    let mut hashes = Command::new(runner.join("target/release/xp-hashes"));
    crate::gate::env::scrub(&mut hashes);
    hashes
        .arg(&scenario)
        .arg(ticks.to_string())
        .env_remove("RAYON_NUM_THREADS");
    Ok(run(&mut hashes, "xp runner")?
        .lines()
        .map(String::from)
        .collect())
}

/// Runs `cmd`; its stdout, or an error with the tail of its stderr.
/// Its stdout, or the fixed `<label> failed (exit N)`: the container runs this next to the held-out scenarios, so
/// no stderr or stdout of a failed step ever leaves it.
fn run(cmd: &mut Command, label: &str) -> anyhow::Result<String> {
    let out = cmd
        .output()
        .map_err(|_| anyhow::anyhow!("{label} could not start"))?;
    if !out.status.success() {
        let code = out.status.code().map_or("signal".into(), |c| c.to_string());
        anyhow::bail!("{label} failed (exit {code})");
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// An error string from the remote side, reduced to its label and exit code: the first line up to its first `: `,
/// only letters, digits, spaces and `._()/-`, at most 160 characters. Held-out text can never come through.
pub fn sanitize(error: &str) -> String {
    let line = error.lines().next().unwrap_or_default();
    let label = line.split(": ").next().unwrap_or_default();
    let kept = label
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || " ._()/-".contains(*c));
    kept.take(160).collect::<String>().trim().to_string()
}

/// The gate flags that decide a verdict, as the container's gate is given them (`--parent` and `--candidate` are
/// passed resolved; `--remote`, `--local` and `--keep-worktrees` are not forwarded).
pub fn forwarded(a: &GateArgs) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    out.extend(a.full.then(|| "--full".into()));
    for (name, value) in [
        ("--no-test-reason", &a.no_test_reason),
        ("--coverage-only", &a.coverage_only),
        ("--refactor", &a.refactor),
        ("--allow-large-step", &a.allow_large_step),
    ] {
        if let Some(v) = value {
            out.extend([name.into(), v.clone()]);
        }
    }
    for (name, list) in [
        ("--allow-protected-edits", &a.allow_protected_edits),
        ("--allow-new-member", &a.allow_new_member),
        ("--allow-answer-key-failure", &a.allow_answer_key_failure),
    ] {
        list.iter()
            .for_each(|v| out.extend([name.into(), v.clone()]));
    }
    out.extend(
        a.allow_foreign_parent
            .then(|| "--allow-foreign-parent".into()),
    );
    out.extend(a.rebaseline.then(|| "--rebaseline".into()));
    out
}

/// A report's rows and timings as the container returns them (`rows` as `[check, STATUS, detail]`).
pub fn emit(report: &Report) -> Value {
    let rows: Vec<Value> = report
        .rows
        .iter()
        .map(|(c, s, d)| json!([c, format!("{s:?}").to_uppercase(), d]))
        .collect();
    let timings: Vec<Value> = report.timings.iter().map(|(n, s)| json!([n, s])).collect();
    json!({ "rows": rows, "timings": timings })
}

/// Ships the gate to Modal and merges the result into `report`, which holds the local `env`, `parent` and `clean`
/// rows. The smallest tuning scenario is hashed on this Mac at the same time, for the cross-platform proof.
pub fn ship(
    report: &mut Report,
    repo: &Path,
    args: &GateArgs,
    parent: &str,
    candidate: &str,
    checks: &[(String, bool)],
) {
    let held = held_out_dir();
    let trust = trusted_tip(repo).map(|tip| (tip, GATE_EPOCH.to_string()));
    ship_with(
        report, repo, args, parent, candidate, checks, &held, trust, None,
    );
}

/// The canonical repository and branch the judge is anchored to. The URL is pinned here, never read from
/// `.git/config`, and the tip is read with `git ls-remote` at gate time: no local ref (which any local process can
/// move) is trusted, and the gate never fetches or moves a local ref.
pub const TRUSTED_URL: &str = "https://github.com/Serious-Business-Software/linterna.git";
pub const TRUSTED_REF: &str = "refs/heads/develop";

/// The oldest allowed judge: the develop commit with the latest gate rules. Update it whenever the gate's
/// rules harden (PROCESS.md 6.1h), so a candidate cannot pick an older, weaker judge.
pub const GATE_EPOCH: &str = "81b385ba4acd01e7a13bed4bff3179d5442865df";

/// The sha `TRUSTED_REF` names in `git ls-remote` output; anything else is an error.
pub fn parse_ls_remote(out: &str) -> Result<String, String> {
    let mut lines = out.lines().filter(|l| !l.trim().is_empty());
    match (lines.next().and_then(|l| l.split_once('\t')), lines.next()) {
        (Some((sha, name)), None)
            if name == TRUSTED_REF
                && sha.len() == 40
                && sha.bytes().all(|b| b.is_ascii_hexdigit()) =>
        {
            Ok(sha.to_string())
        }
        _ => Err(format!(
            "git ls-remote did not name {TRUSTED_REF} exactly once"
        )),
    }
}

/// The trusted tip from the canonical repository (fails closed when it cannot be reached).
/// `TRUSTED_URL` after any `url.*` rewrite git would apply, asked outside every repository (no repository config).
pub fn effective_url() -> Result<String, String> {
    let out = git(
        &std::env::temp_dir(),
        &["ls-remote", "--get-url", TRUSTED_URL],
    );
    Ok(out.map_err(|e| format!("{e:#}"))?.trim().to_string())
}

/// The trusted tip from the canonical repository, asked outside the repository so its config cannot rewrite the
/// URL (fails closed when the URL is rewritten or unreachable).
pub fn trusted_tip(_repo: &Path) -> Result<String, String> {
    match effective_url()? {
        url if url == TRUSTED_URL => {}
        url => return Err(format!("git rewrites {TRUSTED_URL} to {url}")),
    }
    let out = git(&std::env::temp_dir(), &ls_remote_args())
        .map_err(|e| format!("{TRUSTED_URL} is unreachable: {e:#}"))?;
    parse_ls_remote(&out)
}

/// The arguments for the trusted-tip lookup. The gate's git ignores global and system config, which also drops any
/// credential helper, so a private canonical repository needs one named here: the list is cleared, then the GitHub
/// CLI is the only helper. The URL stays pinned and `effective_url` still refuses a rewrite.
pub fn ls_remote_args() -> Vec<&'static str> {
    vec![
        "-c",
        "credential.helper=",
        "-c",
        "credential.helper=!gh auth git-credential",
        "ls-remote",
        TRUSTED_URL,
        TRUSTED_REF,
    ]
}

/// Writes the judge's Modal app into a new private directory outside the repository (0700, the file created new)
/// and reads it back; the directory and file, or an error when anything differs.
pub fn write_private(bytes: &[u8]) -> Result<(PathBuf, PathBuf), String> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    let dir =
        std::env::temp_dir().join(format!("linterna-judge-{}-{}", std::process::id(), nanos()));
    let fail = |e: std::io::Error| format!("writing the judge's Modal app: {e}");
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&dir)
        .map_err(fail)?;
    let file = dir.join("gate.py");
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&file)
        .map_err(fail)?;
    f.write_all(bytes).map_err(fail)?;
    drop(f);
    match std::fs::read(&file).map_err(fail)? == bytes {
        true => Ok((dir, file)),
        false => Err("the judge's Modal app changed after writing".into()),
    }
}

/// The judge: the merge-base of the candidate and the trusted `tip`, whose xtask has passed the gate and been
/// pushed. Never the parent (with `--allow-foreign-parent` too) or the candidate. Fails closed when the tip is not
/// present locally, there is no merge-base, the judge predates `epoch`, or the parent does not descend from it.
pub fn judge(
    repo: &Path,
    parent: &str,
    candidate: &str,
    tip: &str,
    epoch: &str,
) -> Result<String, String> {
    let shallow =
        git(repo, &["rev-parse", "--is-shallow-repository"]).map_err(|e| format!("{e:#}"))?;
    let grafts =
        git(repo, &["rev-parse", "--git-path", "info/grafts"]).map_err(|e| format!("{e:#}"))?;
    if shallow.trim() != "false" || repo.join(grafts.trim()).exists() {
        return Err("the repository is shallow or grafted; the judge cannot be trusted".into());
    }
    let spec = format!("{tip}^{{commit}}");
    git(repo, &["cat-file", "-e", &spec])
        .map_err(|_| format!("the trusted tip {tip} is not in this repository; fetch it"))?;
    let base = git(repo, &["merge-base", candidate, tip])
        .map_err(|e| format!("no merge-base with {tip}: {e:#}"))?;
    let base = base.trim().to_string();
    git(repo, &["merge-base", "--is-ancestor", epoch, &base])
        .map_err(|_| format!("rebase onto develop: the judge predates gate epoch {epoch}"))?;
    git(repo, &["merge-base", "--is-ancestor", &base, parent])
        .map_err(|_| format!("the parent {parent} does not descend from the judge {base}"))?;
    Ok(base)
}

/// `ship` with the held-out directory and the `PATH` for `modal` given (tests use a fake `modal`). The Modal app
/// is the parent's `xtask/modal/gate.py` too, exported to a private directory; a parent without one fails closed.
#[allow(clippy::too_many_arguments)]
pub fn ship_with(
    report: &mut Report,
    repo: &Path,
    args: &GateArgs,
    parent: &str,
    candidate: &str,
    checks: &[(String, bool)],
    held: &Path,
    trust: Result<(String, String), String>,
    path: Option<OsString>,
) {
    let judged =
        trust.and_then(|(tip, epoch)| Ok((judge(repo, parent, candidate, &tip, &epoch)?, tip)));
    let gate = judged
        .as_ref()
        .map_or("unresolved".to_string(), |j| j.0.clone());
    let gate = gate.as_str();
    let tier = if args.full { Tier::Full } else { Tier::Step };
    let started = Instant::now();
    let work = repo.join(format!("target/gate/xp-{}", std::process::id()));
    let lock = git(repo, &["show", &format!("{candidate}:Cargo.lock")]).unwrap_or_default();
    let bindgen = checked_bindgen_version(
        &crate::web::locked_version(&lock, "wasm-bindgen").unwrap_or_default(),
    );
    let exported = judged.clone().map(drop).and_then(|()| {
        git_bytes(repo, &["show", &format!("{gate}:xtask/modal/gate.py")])
            .map_err(|e| format!("the gate source {gate} has no Modal app: {e:#}"))
            .and_then(|text| write_private(&text))
    });
    let mut dir = None;
    let remote = exported
        .and_then(|(d, app)| {
            dir = Some(d);
            Ok((
                app,
                payload(repo, gate, parent, candidate, &forwarded(args), held)?,
            ))
        })
        .and_then(|(app, stdin)| {
            let bindgen = bindgen?;
            invoke(&ModalCall {
                app,
                stdin,
                env: vec![("LINTERNA_WASM_BINDGEN".into(), bindgen)],
                timeout: TIMEOUT,
                path,
            })
        });
    if let Some(d) = dir {
        let _ = std::fs::remove_dir_all(d);
    }
    // Only after the export, the bundle and the upload: the local hash run builds candidate code.
    let t = Instant::now();
    let local_xp = xp_hashes(repo, candidate, tier, &work);
    let xp_secs = t.elapsed().as_secs_f64();
    let remote_secs: f64 = remote
        .as_ref()
        .map_or(0.0, |r| r.timings.iter().map(|t| t.1).sum());
    let wall = started.elapsed().as_secs_f64();
    merge(report, remote, local_xp, checks);
    if let Some(env) = report.rows.iter_mut().find(|r| r.0 == "env") {
        env.2 = match &judged {
            Ok((j, t)) => format!(
                "{}; judge {j}, the merge-base of the candidate and {TRUSTED_URL} {TRUSTED_REF} at {t} (gate epoch {GATE_EPOCH})",
                env.2
            ),
            Err(e) => format!("{}; judge unresolved: {e}", env.2),
        };
    }
    let overhead = (wall - remote_secs - xp_secs).max(0.0);
    report.note_time(
        "remote overhead (upload, image, scheduling, cache)",
        overhead,
    );
    report.note_time(
        "cross-platform hashes on this Mac (after the upload)",
        xp_secs,
    );
}

/// `ETXTBSY`, the same number on Linux and macOS.
const TEXT_FILE_BUSY: i32 = 26;

/// Spawns `cmd`, retrying up to `tries` times while the executable is busy (`ETXTBSY`). On Linux a program that was
/// just written can be refused for a moment while another thread's fork still holds its file open, as happens in
/// parallel tests that write a fake CLI and run it (F-175). Any other error is returned at once.
pub fn spawn_retrying_busy(
    cmd: &mut std::process::Command,
    tries: u32,
    wait: std::time::Duration,
) -> std::io::Result<std::process::Child> {
    let mut left = tries.max(1);
    loop {
        match cmd.spawn() {
            Err(e) if e.raw_os_error() == Some(TEXT_FILE_BUSY) && left > 1 => {
                left -= 1;
                std::thread::sleep(wait);
            }
            other => return other,
        }
    }
}
