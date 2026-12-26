//! A speed test's numbers: warm-up left out, dropped frames counted, and the report kept after every section.

use game::Event;
use game::speed_test::{DONE, SECTION};
use runtime::power::{Heat, PowerState};
use runtime::speed_test::{SpeedFrame, SpeedLog, SpeedTest, WARM_UP_NS, dropped};
use std::sync::atomic::{AtomicU32, Ordering};

const MS: u64 = 1_000_000;

fn event(kind: &'static str, id: u32) -> Event {
    Event { kind, id, value: 0 }
}

fn frame(interval_ms: u64, heat: Heat) -> SpeedFrame<'static> {
    SpeedFrame {
        interval_ns: interval_ms * MS,
        cpu_ns: 2 * MS,
        gpu_ns: &[5 * MS],
        target_hz: 100,
        power: PowerState {
            heat,
            saving: false,
        },
        drawn: "full",
    }
}

#[test]
fn a_late_frame_drops_the_refreshes_it_missed() {
    assert_eq!(dropped(16_600_000, 60), 0);
    assert_eq!(dropped(17_900_000, 60), 0);
    assert_eq!(dropped(33_300_000, 60), 1);
    assert_eq!(dropped(33_300_000, 120), 3);
    assert_eq!(dropped(8_000_000, 60), 0);
    assert_eq!(dropped(1, 0), 0);
}

#[test]
fn a_section_leaves_its_warm_up_out() {
    let mut log = SpeedLog::new(SpeedTest {
        sections: &["plain", "lights"],
        file: None,
    });
    log.frame(&frame(10, Heat::Cool));
    assert!(!log.events(&[event(SECTION, 1)]));
    for _ in 0..WARM_UP_NS / (50 * MS) {
        log.frame(&frame(50, Heat::Cool));
    }
    for _ in 0..98 {
        log.frame(&frame(10, Heat::Warm));
    }
    log.frame(&frame(30, Heat::Hot));
    log.frame(&frame(30, Heat::Hot));
    assert!(log.lines()[0].starts_with("lights: 96 fps, CPU 2.0, GPU 5.0 ms, 4 dropped, hot"));
    assert!(log.events(&[event(DONE, 0)]));
    let report = log.report();
    assert!(report.finished);
    let [lights] = &report.sections[..] else {
        panic!("one section: {report:?}");
    };
    assert_eq!((lights.name.as_str(), lights.frames), ("lights", 100));
    assert_eq!((lights.dropped, lights.target_hz), (4, 100));
    assert_eq!((lights.frame_ms.median, lights.frame_ms.p99), (10.0, 30.0));
    assert_eq!(lights.cpu_ms.median, 2.0);
    assert_eq!(lights.gpu_ms.map(|g| g.max), Some(5.0));
    assert_eq!(lights.heat, ["cool", "hot"]);
    assert_eq!(lights.drawn, "full");
    assert_eq!(log.lines().len(), 1);
}

#[test]
fn a_test_cut_short_keeps_the_sections_it_finished() {
    static CALL: AtomicU32 = AtomicU32::new(0);
    let call = CALL.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("speed_test_{}_{call}", std::process::id()));
    let file = dir.join("deep/speed.json");
    let mut log = SpeedLog::new(SpeedTest {
        sections: &["one", "two"],
        file: Some(file.clone()),
    });
    log.events(&[event(SECTION, 0)]);
    assert!(log.events(&[event(SECTION, 1)]));
    let line = log.write().expect("the report is written");
    let kept: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).expect("kept")).expect("JSON");
    std::fs::remove_dir_all(&dir).expect("the test's own folder");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&line).ok(),
        Some(kept.clone())
    );
    assert_eq!(kept["finished"], false);
    assert_eq!(kept["sections"][0]["name"], "one");
    assert_eq!(kept["sections"].as_array().map(Vec::len), Some(1));
}
