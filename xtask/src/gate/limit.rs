//! Wall-clock limits for runs of a new test on the parent (GG-1). A test that blocks there (an open stdin, a tick loop
//! to `u32::MAX`) would otherwise hold red_green until the gate job times out.

use anyhow::{Context, Result};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// How long one run of a new test file on the parent may take, unless `--parent-run-limit` says otherwise. It covers
/// running the tests only: red_green builds them first, without a limit.
pub const DEFAULT_PARENT_RUN_LIMIT: Duration = Duration::from_secs(300);

/// A finished or killed run: its exit status, its stdout and stderr (what it printed before a kill, too) and whether
/// the limit ended it.
#[derive(Debug)]
pub struct Limited {
    pub ok: bool,
    pub output: String,
    pub timed_out: bool,
}

static RUNS: AtomicU32 = AtomicU32::new(0);

/// Runs `cmd` with no stdin, in a process group of its own, for at most `limit`. Past the limit it kills the whole
/// group with SIGKILL before reaping the leader (so the group id cannot have been reused), so neither cargo nor the
/// test binary nor anything a test started is left running. Output goes to an unnamed temporary file rather than a
/// pipe, so a descendant that escaped the group can never keep the gate waiting for end of file.
pub fn run_limited(cmd: &mut Command, limit: Duration) -> Result<Limited> {
    let mut file = output_file()?;
    let (ok, timed_out) = run_into(cmd, limit, &file)?;
    let mut output = Vec::new();
    file.seek(SeekFrom::Start(0))?;
    file.read_to_end(&mut output)?;
    let output = String::from_utf8_lossy(&output).into_owned();
    Ok(Limited {
        ok,
        output,
        timed_out,
    })
}

/// A file only the gate can open, unlinked as soon as it exists: created exclusively (an existing path or a planted
/// symlink fails instead of being followed) with mode 0600, and read back through the same descriptor.
fn output_file() -> Result<File> {
    let n = RUNS.fetch_add(1, Ordering::SeqCst);
    let name = format!("xtask-limited-{}-{n}.log", std::process::id());
    let path = std::env::temp_dir().join(name);
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .with_context(|| format!("creating {}", path.display()))?;
    std::fs::remove_file(&path).with_context(|| format!("unlinking {}", path.display()))?;
    Ok(file)
}

fn run_into(cmd: &mut Command, limit: Duration, file: &File) -> Result<(bool, bool)> {
    cmd.stdin(Stdio::null())
        .stdout(file.try_clone()?)
        .stderr(file.try_clone()?)
        .process_group(0);
    let mut child = cmd.spawn().context("starting a limited run")?;
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok((status.success(), false));
        }
        if started.elapsed() >= limit {
            // The leader is not reaped yet, so its pid still names this group.
            let group = format!("-{}", child.id());
            let killed = Command::new("kill")
                .args(["-KILL", "--", &group])
                .stdin(Stdio::null())
                .output();
            if !killed.is_ok_and(|o| o.status.success()) {
                let _ = child.kill();
            }
            child.wait()?;
            return Ok((false, true));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The tests a `--list` run names (`<name>: test` lines) that have no result line (`test <name> ... `) in a run's
/// partial output, in list order.
pub fn unfinished(list: &str, partial: &str) -> Vec<String> {
    let finished: Vec<&str> = partial
        .lines()
        .filter_map(|l| Some(l.strip_prefix("test ")?.split_once(" ... ")?.0))
        .collect();
    list.lines()
        .filter_map(|l| l.strip_suffix(": test"))
        .filter(|name| !finished.contains(name))
        .map(String::from)
        .collect()
}

/// The red_green failure for a parent run the limit ended.
pub fn hang_detail(path: &str, tests: &[String], secs: u64) -> String {
    let who = match tests {
        [] => "a test".to_string(),
        named => named.join(", "),
    };
    format!(
        "{path}: {who} did not finish within {secs} s on the parent (a new test must fail fast on the parent, not hang)"
    )
}
