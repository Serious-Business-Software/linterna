//! Chrome trace event JSON export (`chrome://tracing` and Perfetto) for recorded profiler scopes.

use crate::profiler::Profiler;
use serde::Serialize;
use std::path::Path;

/// Counts returned when exporting a Chrome trace.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TraceExport {
    /// Number of recorded ticks included in the export.
    pub ticks: usize,
    /// Number of complete (`ph: "X"`) trace events emitted.
    pub events: usize,
}

#[derive(Serialize)]
struct TraceFile<'a> {
    #[serde(rename = "displayTimeUnit")]
    display_time_unit: &'static str,
    #[serde(rename = "traceEvents")]
    trace_events: Vec<TraceEvent<'a>>,
}

#[derive(Serialize)]
struct TraceEvent<'a> {
    name: &'a str,
    cat: &'static str,
    ph: &'static str,
    ts: f64,
    dur: f64,
    pid: u32,
    tid: u32,
    args: TraceArgs,
}

#[derive(Serialize)]
struct TraceArgs {
    tick: u32,
    depth: u16,
}

/// Serializes up to the last `last_ticks` recorded ticks from `profiler` into Chrome Trace Event
/// JSON (`ph: "X"` complete events, timestamps in microseconds relative to the earliest sample).
pub fn to_chrome_json(profiler: &Profiler, last_ticks: usize) -> (String, TraceExport) {
    let selected: Vec<_> = profiler.recent_ticks(last_ticks).collect();
    let base_ns = selected
        .iter()
        .flat_map(|t| t.profile.scopes.iter().map(|s| s.start_ns))
        .min()
        .unwrap_or(0);

    let mut trace_events = Vec::new();
    for rec in &selected {
        for sample in &rec.profile.scopes {
            let rel_ns = sample.start_ns.saturating_sub(base_ns);
            trace_events.push(TraceEvent {
                name: sample.name,
                cat: "game",
                ph: "X",
                ts: rel_ns as f64 / 1_000.0,
                dur: sample.duration_ns as f64 / 1_000.0,
                pid: 1,
                tid: 1,
                args: TraceArgs {
                    tick: rec.tick,
                    depth: sample.depth,
                },
            });
        }
    }

    let meta = TraceExport {
        ticks: selected.len(),
        events: trace_events.len(),
    };
    let file = TraceFile {
        display_time_unit: "ms",
        trace_events,
    };
    let json = serde_json::to_string(&file).expect("trace event payload always serializes");
    (json, meta)
}

/// Writes up to the last `last_ticks` recorded ticks from `profiler` as Chrome Trace Event JSON to
/// `path`, creating missing parent directories when needed.
pub fn write_chrome_trace(
    profiler: &Profiler,
    last_ticks: usize,
    path: &Path,
) -> std::io::Result<TraceExport> {
    let (json, meta) = to_chrome_json(profiler, last_ticks);
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, json)?;
    Ok(meta)
}
