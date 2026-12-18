//! The coordinator (rule 21): `SshExecutor` splits a batch into contiguous shards weighted by each host's `jobs`,
//! checks each host's checkout, runs `<command> goals worker` there over `ssh`, merges the shards by item index and
//! re-runs a sample of each shard locally before accepting it. A host that is refused, fails or times out has its
//! shard run locally, with a warning.

use crate::frame::read_records;
pub use crate::hosts::{Host, HostsFile, Launch, shell_dir, ssh};
use crate::worker::Shard;
use fixed::rand;
use goals::digest::digest;
use goals::exec::{Batch, Executor, LocalPool, run_one};
use goals::runner::GoalRunner;
use goals::{GoalsError, ResolvedFile, RunRecord, STREAM_SAMPLE};
use std::collections::BTreeMap;
use std::io::{BufReader, Read, Write};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// How long a process may run on after its output is complete before it is killed.
const GRACE: Duration = Duration::from_secs(5);
/// The longest a host check (`git rev-parse`, `git status`) may take.
const CHECK_SECONDS: u64 = 60;

pub struct SshExecutor {
    pub hosts: Vec<Host>,
    pub launch: Launch,
    /// The coordinator's commit and whether its tree is clean: hosts must match it.
    pub commit: String,
    pub clean: bool,
    /// Runs refused and failed shards, and the sampled re-checks.
    pub local: LocalPool,
    /// What went to local: refused and failed hosts.
    pub warnings: Vec<String>,
    /// Which hosts passed the checkout check, once checked.
    accepted: Option<Vec<bool>>,
    /// By host name: run before each batch; the host takes it only if the probe exits 0.
    idle_probes: BTreeMap<String, String>,
}

/// Checks that `records` are the `items` asked for, in order, each with one value per metric.
fn same_items(
    items: &[(u32, u16, u32)],
    records: &[RunRecord],
    metrics: usize,
) -> Result<(), String> {
    for (k, (item, r)) in items.iter().zip(records).enumerate() {
        if (r.candidate, r.profile, r.run) != *item {
            return Err(format!(
                "record {k} is {:?}, not the item {item:?} asked for",
                (r.candidate, r.profile, r.run)
            ));
        }
        if r.metrics.len() != metrics {
            return Err(format!(
                "record {k} has {} metric values, not {metrics}",
                r.metrics.len()
            ));
        }
    }
    Ok(())
}

/// Whether a probe exits 0 (`Some(true)`) or not (`Some(false)`), or `None` when it cannot run or does not finish
/// within `seconds` (it is then killed).
fn answer(mut c: Command, seconds: u64) -> Option<bool> {
    c.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = c.spawn().ok()?;
    reap(&mut child, Duration::from_secs(seconds)).map(|status| status.success())
}

/// The output of a command, or `None` when it cannot run or fails.
/// Waits at most `seconds` for its output and `GRACE` more for it to exit; a command that takes longer is killed.
fn output(mut c: Command, seconds: u64) -> Option<String> {
    c.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = c.spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stdout.read_to_string(&mut text);
        let _ = send.send(text);
    });
    let text = receive.recv_timeout(Duration::from_secs(seconds));
    let grace = if text.is_ok() { GRACE } else { Duration::ZERO };
    let status = reap(&mut child, grace)?;
    let text = text.ok()?;
    status.success().then(|| text.trim().to_string())
}

/// The child's exit status if it exits within `grace`; otherwise it is killed (no status). Wall time here bounds only
/// how long a process lives, never a record.
fn reap(child: &mut Child, grace: Duration) -> Option<ExitStatus> {
    let deadline = Instant::now() + grace;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

impl SshExecutor {
    pub fn new(hosts: Vec<Host>, commit: &str, clean: bool, local: LocalPool) -> SshExecutor {
        SshExecutor {
            hosts,
            launch: ssh,
            commit: commit.to_string(),
            clean,
            local,
            warnings: Vec::new(),
            accepted: None,
            idle_probes: BTreeMap::new(),
        }
    }

    /// The executor with the hosts file's idle probes, by host name.
    pub fn with_idle_probes(self, idle_probes: BTreeMap<String, String>) -> SshExecutor {
        SshExecutor {
            idle_probes,
            ..self
        }
    }

    /// Which of the accepted hosts (by index) may take a batch now, their probes run in parallel: no probe, or a
    /// probe that exits 0 within the check time. A probe that does not answer in time refuses its host for good.
    fn idle(&mut self, accepted: &[usize]) -> Vec<usize> {
        let launch = self.launch;
        let answers: Vec<Option<bool>> = std::thread::scope(|scope| {
            let asks: Vec<_> = accepted
                .iter()
                .map(|&i| {
                    let host = &self.hosts[i];
                    let probe = self.idle_probes.get(&host.name);
                    let seconds = host.timeout_seconds.min(CHECK_SECONDS);
                    scope.spawn(move || {
                        probe.map_or(Some(true), |p| answer(launch(host, p), seconds))
                    })
                })
                .collect();
            asks.into_iter().map(|a| a.join().unwrap_or(None)).collect()
        });
        let mut idle = Vec::new();
        for (&i, answer) in accepted.iter().zip(answers) {
            let name = &self.hosts[i].name;
            let warning = match answer {
                Some(true) => {
                    idle.push(i);
                    continue;
                }
                Some(false) => {
                    format!("host {name} is busy (its idle probe failed); its share runs locally")
                }
                None => {
                    if let Some(accepted) = &mut self.accepted {
                        accepted[i] = false;
                    }
                    format!(
                        "host {name} did not answer its idle probe in time; it is not used again this run"
                    )
                }
            };
            if !self.warnings.contains(&warning) {
                self.warnings.push(warning);
            }
        }
        idle
    }

    /// The executor with another way to reach hosts (tests use a local process).
    pub fn with_launch(self, launch: Launch) -> SshExecutor {
        SshExecutor { launch, ..self }
    }

    /// Checks every host's checkout once: the coordinator's commit and a clean tree, else the host is refused.
    fn check_hosts(&mut self) -> Vec<bool> {
        if let Some(accepted) = &self.accepted {
            return accepted.clone();
        }
        let usable = self.clean
            && self.commit.len() == 40
            && self.commit.bytes().all(|b| b.is_ascii_hexdigit());
        if !usable && !self.hosts.is_empty() {
            let why = "this checkout's commit is unknown or its tree is dirty, so remote hosts are not used";
            self.warnings.push(format!("{why}; running locally"));
        }
        let accepted: Vec<bool> = (0..self.hosts.len())
            .map(|i| usable && self.check(i))
            .collect();
        self.accepted = Some(accepted.clone());
        accepted
    }

    fn check(&mut self, i: usize) -> bool {
        let host = &self.hosts[i];
        let dir = shell_dir(&host.dir);
        let seconds = host.timeout_seconds.min(CHECK_SECONDS);
        let commit = (self.launch)(host, &format!("git -C {dir} rev-parse HEAD"));
        let commit = output(commit, seconds);
        let status = (self.launch)(host, &format!("git -C {dir} status --porcelain"));
        let status = output(status, seconds);
        let why = match (commit, status) {
            (Some(c), Some(s)) if c == self.commit && s.is_empty() => return true,
            (Some(c), Some(_)) if c == self.commit => "its tree is dirty".to_string(),
            (Some(c), Some(_)) => format!("it is at {c}, not {}", self.commit),
            _ => "its checkout could not be read".to_string(),
        };
        let name = &host.name;
        self.warnings.push(format!(
            "host {name} refused: {why}; its share runs locally"
        ));
        false
    }

    /// Runs `items` on `host`'s worker, within its timeout.
    fn remote(
        &self,
        host: &Host,
        file: &ResolvedFile,
        batch: &Batch,
        items: &[(u32, u16, u32)],
    ) -> Result<Vec<RunRecord>, String> {
        let shard = Shard {
            file: file.clone(),
            items: items.to_vec(),
            candidates: batch.candidates.clone(),
        };
        let input = serde_json::to_vec(&shard).map_err(|e| e.to_string())?;
        let remote = format!(
            "cd {} && {} goals worker --jobs {}",
            shell_dir(&host.dir),
            host.command,
            host.jobs
        );
        let mut c = (self.launch)(host, &remote);
        c.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = c.spawn().map_err(|e| format!("cannot start: {e}"))?;
        let (stdin, stdout) = (child.stdin.take(), child.stdout.take());
        let (send, receive) = mpsc::channel();
        let expected = items.len();
        std::thread::spawn(move || {
            // stdin stays open until the records are read: the worker stops when it closes early (rule 21).
            let mut stdin = stdin;
            if let Some(stdin) = &mut stdin {
                let _ = stdin.write_all(&input).and_then(|()| stdin.flush());
            }
            let read = stdout
                .ok_or_else(|| "no output".to_string())
                .and_then(|out| {
                    read_records(BufReader::new(out), expected).map_err(|e| e.to_string())
                });
            drop(stdin);
            let _ = send.send(read);
        });
        let result = receive.recv_timeout(Duration::from_secs(host.timeout_seconds));
        // A worker that lingers after its END line (or a session it left open) is not waited for.
        reap(
            &mut child,
            if result.is_ok() {
                GRACE
            } else {
                Duration::ZERO
            },
        );
        let records =
            result.map_err(|_| format!("no answer within {} seconds", host.timeout_seconds))??;
        same_items(items, &records, file.metric_names.len())?;
        Ok(records)
    }

    /// Re-runs the shard's sampled items locally: those whose sample value is 0 modulo 64, and at least the 4 lowest.
    fn verify(
        &self,
        runner: &GoalRunner,
        file: &ResolvedFile,
        batch: &Batch,
        start: usize,
        records: &[RunRecord],
        host: &Host,
    ) -> Result<(), GoalsError> {
        let d = digest(records)?;
        let mut values: Vec<(u32, usize)> = (0..records.len())
            .map(|k| (rand(d.a ^ d.b, (start + k) as u32, 0, STREAM_SAMPLE), k))
            .collect();
        values.sort_unstable();
        let sample = values
            .iter()
            .enumerate()
            .filter(|(rank, (v, _))| *rank < 4 || v % 64 == 0);
        let mut sample: Vec<usize> = sample.map(|(_, &(_, k))| k).collect();
        sample.sort_unstable();
        for k in sample {
            if run_one(runner, file, batch, batch.items[start + k])? != records[k] {
                let (host, item) = (host.name.clone(), (start + k) as u32);
                return Err(GoalsError::RemoteDivergence { host, item });
            }
        }
        Ok(())
    }
}

/// Contiguous shards of `n` items weighted by `jobs`: `(start, end)` per host, the remainder to the last.
fn shards(n: usize, jobs: &[u32]) -> Vec<(usize, usize)> {
    let total: u64 = jobs.iter().map(|&j| u64::from(j.max(1))).sum();
    let mut start = 0;
    let mut out = Vec::new();
    for (i, &j) in jobs.iter().enumerate() {
        let end = if i + 1 == jobs.len() {
            n
        } else {
            start + (n as u64 * u64::from(j.max(1)) / total) as usize
        };
        out.push((start, end.min(n)));
        start = end.min(n);
    }
    out
}

impl Executor for SshExecutor {
    fn run(
        &mut self,
        runner: &GoalRunner,
        file: &ResolvedFile,
        batch: &Batch,
    ) -> Result<Vec<RunRecord>, GoalsError> {
        let accepted: Vec<usize> = (self.check_hosts().iter().enumerate())
            .filter_map(|(i, ok)| ok.then_some(i))
            .collect();
        // Probed before each batch: a host busy now may be idle for the next one.
        let hosts: Vec<Host> = (self.idle(&accepted).into_iter())
            .map(|i| self.hosts[i].clone())
            .collect();
        if hosts.is_empty() {
            return self.local.run(runner, file, batch);
        }
        let ranges = shards(
            batch.items.len(),
            &hosts.iter().map(|h| h.jobs).collect::<Vec<_>>(),
        );
        let this = &*self;
        let answers: Vec<Result<Vec<RunRecord>, String>> = std::thread::scope(|s| {
            let handles: Vec<_> = hosts
                .iter()
                .zip(&ranges)
                .map(|(h, &(a, b))| {
                    // A host with an empty share (more hosts than items) is not started.
                    s.spawn(move || match a == b {
                        true => Ok(Vec::new()),
                        false => this.remote(h, file, batch, &batch.items[a..b]),
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|h| {
                    h.join()
                        .unwrap_or_else(|_| Err("the shard thread panicked".into()))
                })
                .collect()
        });
        let mut merged = Vec::with_capacity(batch.items.len());
        for ((host, &(a, b)), answer) in hosts.iter().zip(&ranges).zip(answers) {
            let records = match answer {
                Ok(records) => {
                    self.verify(runner, file, batch, a, &records, host)?;
                    records
                }
                Err(why) => {
                    self.warnings.push(format!(
                        "host {} failed ({why}); its shard runs locally",
                        host.name
                    ));
                    let part = Batch {
                        items: batch.items[a..b].to_vec(),
                        candidates: batch.candidates.clone(),
                    };
                    self.local.run(runner, file, &part)?
                }
            };
            merged.extend(records);
        }
        Ok(merged)
    }
}
