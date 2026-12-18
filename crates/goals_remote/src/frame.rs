//! The worker's output framing (rule 21): one `LGW1 <json>` line per record and a final `LGW1 END <count>` line.
//! Lines without the prefix (cargo's build output, a test harness's lines) are not the worker's and are ignored.

use goals::RunRecord;
use std::io::{BufRead, Read};

/// The prefix of every line the worker writes.
pub const PREFIX: &str = "LGW1 ";
/// The longest line read, in bytes: far above any record (heat positions are capped per record), and a bound on
/// what one line from a host can make the coordinator hold.
pub const MAX_LINE: usize = 4 << 20;

/// Why a worker's output is not a complete shard; the coordinator treats each as a failed host.
#[derive(Debug, thiserror::Error)]
pub enum FrameError {
    #[error("reading the worker's output: {0}")]
    Io(#[from] std::io::Error),
    #[error("line {line} is framed but is not a record: {reason}")]
    BadLine { line: usize, reason: String },
    #[error("line {line} is longer than {MAX_LINE} bytes")]
    LineTooLong { line: usize },
    #[error("line {line} is not UTF-8")]
    NotText { line: usize },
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
pub fn read_records(
    mut output: impl BufRead,
    expected: usize,
) -> Result<Vec<RunRecord>, FrameError> {
    let mut records = Vec::new();
    let mut bytes = Vec::new();
    for i in 0.. {
        bytes.clear();
        let limit = (MAX_LINE + 1) as u64;
        if (&mut output).take(limit).read_until(b'\n', &mut bytes)? == 0 {
            break;
        }
        if bytes.last() == Some(&b'\n') {
            bytes.pop();
        } else if bytes.len() > MAX_LINE {
            return Err(FrameError::LineTooLong { line: i + 1 });
        }
        let line = std::str::from_utf8(&bytes).map_err(|_| FrameError::NotText { line: i + 1 })?;
        let line = line.strip_suffix('\r').unwrap_or(line);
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
