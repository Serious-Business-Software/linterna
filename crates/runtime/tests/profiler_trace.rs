//! Chrome trace event JSON export (`chrome://tracing` and Perfetto) and `LiveSession::step_profiled`.

use game::profile::{ProfileClock, ScopeRecorder, ScopeSample, TickProfile};
use game::session::Session;
use game::{Inputs, buttons};
use pong::{Pong, PongConfig};
use runtime::launch::{LiveSession, MemoryProfile, ScriptedClock};
use runtime::profiler::Profiler;
use runtime::trace::{TraceExport, to_chrome_json, write_chrome_trace};
use serde_json::Value;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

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
fn chrome_trace_json_exports_last_n_ticks_with_relative_microseconds() {
    let mut profiler = Profiler::with_window(10);
    for tick in 0..5u32 {
        let base = u64::from(tick) * 1_000_000 + 5_000_000;
        let profile = TickProfile {
            scopes: vec![
                sample("tick", None, 0, base, 500_000),
                sample("physics", Some(0), 1, base + 50_000, 200_000),
                sample("ai", Some(0), 1, base + 300_000, 100_000),
            ],
            dropped: 0,
        };
        profiler.record_tick(tick, 500_000, profile);
    }

    let (json, meta) = to_chrome_json(&profiler, 2);
    assert_eq!(
        meta,
        TraceExport {
            ticks: 2,
            events: 6,
        }
    );

    let parsed: Value = serde_json::from_str(&json).expect("valid JSON");
    assert_eq!(parsed["displayTimeUnit"], "ms");
    let events = parsed["traceEvents"].as_array().expect("traceEvents array");
    assert_eq!(events.len(), 6);

    // Exported ticks are ticks 3 and 4; base timestamp is tick 3's start (8_000_000 ns -> 0.0 us).
    assert_eq!(events[0]["name"], "tick");
    assert_eq!(events[0]["ph"], "X");
    assert_eq!(events[0]["ts"], 0.0);
    assert_eq!(events[0]["dur"], 500.0);
    assert_eq!(events[0]["args"]["tick"], 3);
    assert_eq!(events[0]["args"]["depth"], 0);

    assert_eq!(events[1]["name"], "physics");
    assert_eq!(events[1]["ts"], 50.0);
    assert_eq!(events[1]["dur"], 200.0);
    assert_eq!(events[1]["args"]["depth"], 1);

    assert_eq!(events[3]["name"], "tick");
    assert_eq!(events[3]["ts"], 1000.0);
    assert_eq!(events[3]["args"]["tick"], 4);

    // Requesting 0 ticks produces an empty traceEvents list.
    let (empty_json, empty_meta) = to_chrome_json(&profiler, 0);
    assert_eq!(
        empty_meta,
        TraceExport {
            ticks: 0,
            events: 0
        }
    );
    let empty_val: Value = serde_json::from_str(&empty_json).unwrap();
    assert_eq!(empty_val["traceEvents"].as_array().unwrap().len(), 0);
}

#[test]
fn write_chrome_trace_writes_valid_json_file() {
    let mut profiler = Profiler::with_window(4);
    profiler.record_tick(
        1,
        100_000,
        TickProfile {
            scopes: vec![sample("render", None, 0, 2_000_000, 75_500)],
            dropped: 0,
        },
    );

    let dir = std::env::temp_dir().join(format!("linterna-trace-test-{}", std::process::id()));
    let path = dir.join("nested").join("trace.json");
    let export = write_chrome_trace(&profiler, 10, &path).expect("write trace");
    assert_eq!(
        export,
        TraceExport {
            ticks: 1,
            events: 1
        }
    );

    let text = std::fs::read_to_string(&path).expect("read written trace");
    let val: Value = serde_json::from_str(&text).expect("parse written trace");
    assert_eq!(val["traceEvents"][0]["name"], "render");
    assert_eq!(val["traceEvents"][0]["dur"], 75.5);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn live_session_step_profiled_matches_step_bit_for_bit() {
    struct StepClock(AtomicU64);
    impl ProfileClock for StepClock {
        fn now_ns(&self) -> u64 {
            self.0.fetch_add(1_000, Ordering::Relaxed)
        }
    }

    let s1 = Session::<Pong>::new(PongConfig::default(), 5, 60).unwrap();
    let s2 = Session::<Pong>::new(PongConfig::default(), 5, 60).unwrap();
    let mut plain: LiveSession<Pong, MemoryProfile, ScriptedClock> =
        LiveSession::from_session(s1, None, 60).unwrap();
    let mut profiled: LiveSession<Pong, MemoryProfile, ScriptedClock> =
        LiveSession::from_session(s2, None, 60).unwrap();
    let mut recorder = ScopeRecorder::new(Arc::new(StepClock(AtomicU64::new(0))));

    for tick in 0..30u32 {
        let mut inputs = Inputs::default();
        if tick == 0 {
            inputs.players[0].buttons = buttons::START;
        }
        inputs.players[0].axis[1] = if tick % 2 == 0 { 1 } else { -1 };
        let h1 = plain.step(&inputs);
        recorder.reset();
        let h2 = profiled.step_profiled(&inputs, &mut recorder);
        assert_eq!(h1, h2);
    }

    assert_eq!(plain.session().record(), profiled.session().record());
}
