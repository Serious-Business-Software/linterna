//! Design by goals on the owner's hosts (rule 21) from the command line: `--remote hosts.json` on `evaluate` and
//! `tune`, and `linterna goals worker`, which a host runs.

use crate::Catalog;
use crate::cli::WorkerArgs;
use crate::goals_cmd::{read, runner_for, source};
use anyhow::Context;
use goals::exec::{Batch, Executor, LocalPool};
use goals::report::Tree;
use goals::{GoalRunner, GoalsError, ResolvedFile, RunRecord};
use goals_remote::ssh::{HostsFile, SshExecutor};
use serde_json::Value;
use std::io::{Read, Write};
use std::path::Path;

/// The executor of a command: this machine's threads, or the hosts of a hosts file.
pub(crate) enum Exec {
    Local(LocalPool),
    Remote(SshExecutor),
}

impl Executor for Exec {
    fn run(
        &mut self,
        runner: &GoalRunner,
        file: &ResolvedFile,
        batch: &Batch,
    ) -> Result<Vec<RunRecord>, GoalsError> {
        match self {
            Exec::Local(pool) => pool.run(runner, file, batch),
            Exec::Remote(hosts) => hosts.run(runner, file, batch),
        }
    }
}

impl Exec {
    /// Prints what went to local instead of a host: refused and failed hosts.
    pub(crate) fn warn(&self, err: &mut dyn Write) -> anyhow::Result<()> {
        if let Exec::Remote(hosts) = self {
            for w in &hosts.warnings {
                writeln!(err, "warning: {w}")?;
            }
        }
        Ok(())
    }
}

/// `jobs` threads here, or with `remote` the hosts it lists, checked against the game's checkout at `root`.
pub(crate) fn executor(
    catalog: &Catalog,
    game: &str,
    root: &Path,
    remote: Option<&Path>,
    jobs: Option<u32>,
) -> anyhow::Result<Exec> {
    let local = LocalPool::new(jobs);
    let Some(path) = remote else {
        return Ok(Exec::Local(local));
    };
    let hosts: HostsFile = serde_json::from_str(&read(path)?)
        .with_context(|| format!("reading {}", path.display()))?;
    hosts
        .check()
        .map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
    let here = source(catalog, game, root);
    let clean = here.game_tree == Tree::Clean;
    let probes = hosts.idle_probes;
    Ok(Exec::Remote(
        SshExecutor::new(hosts.hosts, &here.game_commit, clean, local).with_idle_probes(probes),
    ))
}

/// `linterna goals worker`: reads a shard from `input`, runs it with the bot it names and writes its framed records
/// to `output` (rule 21); returns the count.
pub fn worker(
    catalog: &Catalog,
    args: &WorkerArgs,
    mut input: impl Read,
    output: impl Write,
) -> anyhow::Result<u32> {
    let mut bytes = Vec::new();
    input.read_to_end(&mut bytes).context("reading the shard")?;
    let head: Value = serde_json::from_slice(&bytes).context("reading the shard")?;
    let file = &head["file"]["file"];
    let game = file["game"].as_str().unwrap_or_default();
    let bot = file["players"][0]["bot"].as_str().unwrap_or_default();
    let runner = runner_for(catalog, game, bot)?;
    Ok(goals_remote::worker::serve(
        &runner,
        &bytes[..],
        output,
        args.jobs,
    )?)
}

/// `linterna goals worker` on stdin: reads one shard, then watches stdin, which the coordinator keeps open until it
/// has the records; if it closes first the coordinator gave up (its `ssh` was stopped at a timeout), and the process
/// exits rather than run the rest of the shard on the host.
pub fn worker_on_stdin(
    catalog: &Catalog,
    args: &WorkerArgs,
    output: impl Write,
) -> anyhow::Result<u32> {
    let mut stdin = std::io::stdin().lock();
    let shard: Value = serde_json::Deserializer::from_reader(&mut stdin)
        .into_iter()
        .next()
        .context("no shard on stdin")?
        .context("reading the shard")?;
    drop(stdin);
    std::thread::spawn(|| {
        let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
        eprintln!(
            "goals worker: stdin closed before the shard finished (the coordinator gave up, or a wrapper or `ssh -n` \
             detached stdin); stopping"
        );
        std::process::exit(3);
    });
    worker(catalog, args, &serde_json::to_vec(&shard)?[..], output)
}
