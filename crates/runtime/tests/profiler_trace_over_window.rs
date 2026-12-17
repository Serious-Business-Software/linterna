//! Chrome trace export when requested `ticks` exceeds the profiler's rolling window (including
//! `usize::MAX`, empty profiler, and via the developer console `trace` command).

use game::profile::{ScopeSample, TickProfile};
use game::session::Session;
use pong::{Pong, PongConfig};
use runtime::console::{ConsoleTarget, DevConsole};
use runtime::overlay::DebugOverlay;
use runtime::profiler::Profiler;
use runtime::trace::{TraceExport, to_chrome_json};
use serde_json::Value;

fn sample(
    name: &'static str,
    parent: Option<u16>,
    depth: u16,
    start_ns: u64,
    duration_ns: u64,
) -> ScopeSample {
    ScopeSample {
        name,
        parent,
        depth,
        start_ns,
        duration_ns,
    }
}

#[test]
fn trace_export_clamps_to_rolling_window_when_requested_ticks_exceeds_window() {
    let mut profiler = Profiler::with_window(4);

    // Empty profiler with ticks > window exports 0 ticks and 0 events cleanly.
    let (empty_json, empty_meta) = to_chrome_json(&profiler, 100);
    assert_eq!(
        empty_meta,
        TraceExport {
            ticks: 0,
            events: 0,
        }
    );
    let empty_val: Value = serde_json::from_str(&empty_json).unwrap();
    assert!(empty_val["traceEvents"].as_array().unwrap().is_empty());

    // Record 7 ticks into a 4-tick window; only ticks 3, 4, 5, 6 remain.
    for tick in 0..7u32 {
        let base = u64::from(tick) * 1_000_000 + 2_000_000;
        let profile = TickProfile {
            scopes: vec![
                sample("tick", None, 0, base, 400_000),
                sample("draw", Some(0), 1, base + 400_000, 150_000),
            ],
            dropped: 0,
        };
        profiler.record_tick(tick, 550_000, profile);
    }

    // Request far more ticks than the window size (100 and usize::MAX).
    for requested in [100usize, usize::MAX] {
        let (json, meta) = to_chrome_json(&profiler, requested);
        assert_eq!(
            meta,
            TraceExport {
                ticks: 4,
                events: 8,
            }
        );
        let parsed: Value = serde_json::from_str(&json).expect("valid trace JSON");
        let events = parsed["traceEvents"].as_array().unwrap();
        assert_eq!(events.len(), 8);
        // Earliest retained tick is tick 3, so its start is normalized to 0.0 us.
        assert_eq!(events[0]["args"]["tick"], 3);
        assert_eq!(events[0]["ts"], 0.0);
        assert_eq!(events[6]["args"]["tick"], 6);
        assert_eq!(events[6]["ts"], 3000.0);
    }

    // Console `trace` command with ticks > window writes the clamped 4 ticks cleanly.
    let session = Session::<Pong>::new(PongConfig::default(), 1, 60).unwrap();
    let mut overlay = DebugOverlay::new(false, true);
    let mut console = DevConsole::new(true);
    let dir =
        std::env::temp_dir().join(format!("linterna-trace-over-window-{}", std::process::id()));
    let path = dir.join("over_window.trace.json");
    console.execute(
        &format!("trace 500 \"{}\"", path.display()),
        &session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    let line = console.output().back().unwrap();
    assert!(
        line.contains("wrote 4 ticks (8 events)"),
        "unexpected console output: {line}"
    );
    let disk: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(disk["traceEvents"].as_array().unwrap().len(), 8);
    let _ = std::fs::remove_dir_all(&dir);
}
