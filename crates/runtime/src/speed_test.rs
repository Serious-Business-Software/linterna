//! A speed test: a game that goes through sections by itself, and what each of them cost to draw on this device. The
//! game says where it is with `TickCtx::speed_section`; the times stay out here, where no tick can see them.

use crate::overlay::ms;
use crate::power::{Heat, PowerState};
use crate::stats::{FrameStats, StatsSummary};
use game::Event;
use game::speed_test::{DONE, SECTION};
use serde::Serialize;
use std::path::PathBuf;

#[cfg(not(target_arch = "wasm32"))]
pub mod headless;

/// What to measure and where to write it.
#[derive(Clone, Debug, Default)]
pub struct SpeedTest {
    /// The sections' names, by index.
    pub sections: &'static [&'static str],
    /// The JSON report, written again after every section so that a test cut short keeps what it has.
    pub file: Option<PathBuf>,
}

/// The report's file in the game's data folder.
pub const FILE: &str = "speed.json";

/// Time at the start of a section that does not count: meshes and pipelines are made then, and the GPU's times for
/// the section before it are still coming in.
pub const WARM_UP_NS: u64 = 1_000_000_000;

/// Milliseconds of a frame in a section, rounded to hundredths.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Spread {
    pub median: f64,
    pub p99: f64,
    pub max: f64,
}

impl From<StatsSummary> for Spread {
    fn from(s: StatsSummary) -> Spread {
        let ms = |ns: u64| (ns as f64 / 1e4).round() / 100.0;
        Spread {
            median: ms(s.median_ns),
            p99: ms(s.p99_ns),
            max: ms(s.max_ns),
        }
    }
}

/// One section's cost.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct SectionReport {
    pub name: String,
    pub frames: usize,
    /// Frames shown in a second.
    pub fps: f64,
    /// From one frame to the next.
    pub frame_ms: Spread,
    /// The processor's work on a frame, without the wait for the screen.
    pub cpu_ms: Spread,
    /// The GPU's work on a frame; `None` where the device does not say.
    pub gpu_ms: Option<Spread>,
    /// Refreshes at `target_hz` that showed the frame before again.
    pub dropped: u64,
    /// The rate the runner was aiming for at the end of the section.
    pub target_hz: u32,
    /// The device's heat at the start and at the end.
    pub heat: [&'static str; 2],
    /// Whether the player was saving power at the end.
    pub saving: bool,
    /// The level of 3D detail at the end (`game::render::Detail`).
    pub drawn: String,
}

/// The device and the build a report is about.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct SpeedDevice {
    pub game: String,
    pub engine: String,
    pub adapter: String,
    pub pixels: [u32; 2],
    /// The screen's fastest refresh rate, when it says.
    pub screen_hz: Option<u32>,
    pub optimized: bool,
}

/// The whole report.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct SpeedReport {
    pub device: SpeedDevice,
    pub finished: bool,
    pub sections: Vec<SectionReport>,
}

/// One frame, as the runner saw it.
#[derive(Clone, Debug, Default)]
pub struct SpeedFrame<'a> {
    pub interval_ns: u64,
    pub cpu_ns: u64,
    /// The GPU times that arrived since the last frame, oldest first.
    pub gpu_ns: &'a [u64],
    pub target_hz: u32,
    pub power: PowerState,
    pub drawn: &'a str,
}

struct Running {
    name: String,
    elapsed_ns: u64,
    counted_ns: u64,
    frame: FrameStats,
    cpu: FrameStats,
    gpu: FrameStats,
    dropped: u64,
    target_hz: u32,
    heat: Option<[Heat; 2]>,
    saving: bool,
    drawn: String,
}

impl Running {
    fn new(name: String) -> Running {
        let all = || FrameStats::with_window(usize::MAX);
        Running {
            name,
            elapsed_ns: 0,
            counted_ns: 0,
            frame: all(),
            cpu: all(),
            gpu: all(),
            dropped: 0,
            target_hz: 0,
            heat: None,
            saving: false,
            drawn: String::new(),
        }
    }

    fn report(&self) -> SectionReport {
        let (frame, gpu) = (self.frame.summary(), self.gpu.summary());
        let seconds = self.counted_ns.max(1) as f64 / 1e9;
        SectionReport {
            name: self.name.clone(),
            frames: frame.count,
            fps: (frame.count as f64 / seconds * 10.0).round() / 10.0,
            frame_ms: frame.into(),
            cpu_ms: self.cpu.summary().into(),
            gpu_ms: (gpu.count > 0).then(|| gpu.into()),
            dropped: self.dropped,
            target_hz: self.target_hz,
            heat: self.heat.unwrap_or_default().map(Heat::name),
            saving: self.saving,
            drawn: self.drawn.clone(),
        }
    }
}

/// How many refreshes at `hz` passed with nothing new, for a frame that took `interval_ns`.
pub fn dropped(interval_ns: u64, hz: u32) -> u64 {
    let refreshes = (interval_ns as f64 * f64::from(hz) / 1e9).round() as u64;
    refreshes.saturating_sub(1)
}

/// Whether a phone's screen is kept on: always for a game that wants it, and else while a section is measured.
#[derive(Clone, Copy, Debug)]
pub struct KeepAwake {
    game: bool,
    measuring: bool,
}

impl KeepAwake {
    /// For a game whose [`game::Game::KEEP_AWAKE`] is `game`.
    pub fn new(game: bool) -> KeepAwake {
        KeepAwake {
            game,
            measuring: false,
        }
    }

    /// What the phone should do now.
    pub fn on(&self) -> bool {
        self.game || self.measuring
    }

    /// Takes in whether a section is measured. True when the phone has to hear [`KeepAwake::on`] again.
    pub fn measure(&mut self, measuring: bool) -> bool {
        let before = self.on();
        self.measuring = measuring;
        self.on() != before
    }
}

/// Collects a speed test's numbers.
pub struct SpeedLog {
    test: SpeedTest,
    pub device: SpeedDevice,
    running: Option<Running>,
    done: Vec<SectionReport>,
    finished: bool,
}

impl SpeedLog {
    pub fn new(test: SpeedTest) -> SpeedLog {
        SpeedLog {
            test,
            device: SpeedDevice::default(),
            running: None,
            done: Vec::new(),
            finished: false,
        }
    }

    /// Takes in a tick's events. True when a section ended, so that there is something new to write.
    pub fn events(&mut self, events: &[Event]) -> bool {
        let mut ended = false;
        for event in events.iter().filter(|e| [SECTION, DONE].contains(&e.kind)) {
            let last = self.running.take();
            ended |= last.is_some();
            self.done.extend(last.map(|section| section.report()));
            self.finished = event.kind == DONE;
            if !self.finished {
                let name = self.test.sections.get(event.id as usize);
                let name = name.map_or_else(|| format!("section {}", event.id), |n| n.to_string());
                self.running = Some(Running::new(name));
            }
        }
        ended
    }

    /// Counts a frame for the running section, once its warm-up is over.
    pub fn frame(&mut self, frame: &SpeedFrame<'_>) {
        let Some(on) = self.running.as_mut() else {
            return;
        };
        let heat = frame.power.heat;
        on.heat.get_or_insert([heat; 2])[1] = heat;
        on.elapsed_ns = on.elapsed_ns.saturating_add(frame.interval_ns);
        if on.elapsed_ns <= WARM_UP_NS {
            return;
        }
        on.counted_ns += frame.interval_ns;
        on.frame.record(frame.interval_ns);
        on.cpu.record(frame.cpu_ns);
        frame.gpu_ns.iter().for_each(|&ns| on.gpu.record(ns));
        on.dropped += dropped(frame.interval_ns, frame.target_hz);
        (on.target_hz, on.saving) = (frame.target_hz, frame.power.saving);
        if on.drawn != frame.drawn {
            on.drawn = frame.drawn.into();
        }
    }

    /// Whether a section is running. Nobody touches the phone meanwhile, so its screen has to be kept on.
    pub fn measuring(&self) -> bool {
        self.running.is_some()
    }

    pub fn report(&self) -> SpeedReport {
        SpeedReport {
            device: self.device.clone(),
            finished: self.finished,
            sections: self.done.clone(),
        }
    }

    /// Writes the report to the test's file, if it has one, and gives it as one line of JSON.
    pub fn write(&self) -> anyhow::Result<String> {
        let report = self.report();
        if let Some(file) = &self.test.file {
            if let Some(dir) = file.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(file, serde_json::to_string_pretty(&report)?)?;
        }
        Ok(serde_json::to_string(&report)?)
    }

    /// What the screen shows: the running section so far or, at the end, a line for each.
    pub fn lines(&self) -> Vec<String> {
        let line = |s: &SectionReport| {
            let gpu = s.gpu_ms.map_or("?".into(), |g| format!("{:.1}", g.median));
            format!(
                "{}: {:.0} fps, CPU {:.1}, GPU {gpu} ms, {} dropped, {}",
                s.name, s.fps, s.cpu_ms.median, s.dropped, s.heat[1]
            )
        };
        let Some(on) = &self.running else {
            return self.done.iter().map(line).collect();
        };
        let (screen, at) = (self.device.screen_hz, on.frame.summary());
        vec![
            line(&on.report()),
            format!(
                "frame {} ms, p99 {} ms, aiming for {} Hz on a {} Hz screen",
                ms(at.median_ns),
                ms(at.p99_ns),
                on.target_hz,
                screen.map_or("?".into(), |hz| hz.to_string())
            ),
            format!(
                "part {} of {}",
                self.done.len() + 1,
                self.test.sections.len()
            ),
        ]
    }
}
