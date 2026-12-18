//! The worker (rule 21): `linterna goals worker` reads a shard on stdin, runs it on this machine and writes its
//! records, framed, on stdout.

use crate::frame::PREFIX;
use goals::exec::{Batch, Executor, LocalPool};
use goals::runner::GoalRunner;
use goals::{Candidate, GoalsError, ResolvedFile};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};

/// What a coordinator sends a worker: the resolved file and the shard's items with their candidates, as one JSON
/// document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shard {
    pub file: ResolvedFile,
    /// `(candidate, profile, run)`, as `goals::exec::Batch::items`.
    pub items: Vec<(u32, u16, u32)>,
    pub candidates: Vec<Candidate>,
}

fn write_failed(e: std::io::Error) -> GoalsError {
    GoalsError::Other(format!("writing the worker's output: {e}"))
}

/// Reads one shard from `input`, runs it with `runner` on `jobs` threads (`LocalPool`'s default when `None`) and
/// writes one `LGW1 <record>` line per item in item order, then `LGW1 END <count>`; returns the count. Nothing is
/// written for a shard that does not parse or a run that fails, so the coordinator sees no END line.
pub fn serve(
    runner: &GoalRunner,
    input: impl Read,
    mut output: impl Write,
    jobs: Option<u32>,
) -> Result<u32, GoalsError> {
    // Exactly one document, without waiting for the end of the input: the coordinator keeps it open (rule 21).
    let shard: Shard = serde_json::Deserializer::from_reader(input)
        .into_iter()
        .next()
        .unwrap_or_else(|| {
            Err(serde::de::Error::custom(
                "no shard before the end of the input",
            ))
        })
        .map_err(|e| GoalsError::Other(format!("reading the shard: {e}")))?;
    let batch = Batch {
        items: shard.items,
        candidates: shard.candidates,
    };
    let file = runner.reload(&shard.file)?;
    let records = LocalPool::new(jobs).run(runner, &file, &batch)?;
    for record in &records {
        let line = serde_json::to_string(record).map_err(|e| GoalsError::Other(e.to_string()))?;
        writeln!(output, "{PREFIX}{line}").map_err(write_failed)?;
    }
    writeln!(output, "{PREFIX}END {}", records.len()).map_err(write_failed)?;
    output.flush().map_err(write_failed)?;
    Ok(records.len() as u32)
}
