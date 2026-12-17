//! The worker's output framing (rule 21): one `LGW1 <json>` line per record and a final `LGW1 END <count>` line.
//! Lines without the prefix (cargo's build output, a test harness's lines) are not the worker's and are ignored.

use goals::RunRecord;
use std::io::BufRead;

/// The prefix of every line the worker writes.
pub const PREFIX: &str = "LGW1 ";

/// Why a worker's output is not a complete shard; the coordinator treats each as a failed host.
#[derive(Debug, thiserror::Error)]
pub enum FrameError {
    #[error("reading the worker's output: {0}")]
    Io(#[from] std::io::Error),
    #[error("line {line} is framed but is not a record: {reason}")]
    BadLine { line: usize, reason: String },
    #[error("the worker stopped after {records} records without its END line")]
    MissingEnd { records: usize },
    #[error("the worker sent {records} records and END {end} for a shard of {expected}")]
    WrongCount {
        records: usize,
        end: usize,
        expected: usize,
    },
}

/// Reads a worker's records, in the order written, from `output`; the shard had `expected` items. Stops at the
/// END line, whose count must equal both the records read and `expected`.
pub fn read_records(output: impl BufRead, expected: usize) -> Result<Vec<RunRecord>, FrameError> {
    let mut records = Vec::new();
    for (i, line) in output.lines().enumerate() {
        let line = line?;
        let Some(framed) = line.strip_prefix(PREFIX) else {
            continue;
        };
        let bad = |reason: String| FrameError::BadLine {
            line: i + 1,
            reason,
        };
        if let Some(count) = framed.strip_prefix("END ") {
            let end: usize = count
                .trim()
                .parse()
                .map_err(|e| bad(format!("END count: {e}")))?;
            if end != records.len() || end != expected {
                return Err(FrameError::WrongCount {
                    records: records.len(),
                    end,
                    expected,
                });
            }
            return Ok(records);
        }
        records.push(serde_json::from_str(framed).map_err(|e| bad(e.to_string()))?);
    }
    Err(FrameError::MissingEnd {
        records: records.len(),
    })
}
