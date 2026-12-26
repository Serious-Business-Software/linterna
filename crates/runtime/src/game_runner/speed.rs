//! The window's side of a speed test: what each frame cost, given to the log, and the numbers on the screen.

use super::{GameRunner, nanos_since};
use crate::overlay::{draw_panel, panel_height};
use crate::speed_test::{SpeedDevice, SpeedFrame, SpeedLog, SpeedTest};
use game::{DrawList, Game};
use web_time::Instant;

/// The first draw id of the panel, below the debug overlay's.
const DRAW_ID: u32 = 0x7eff_0000;
const MARGIN: i32 = 8;

pub(super) struct Speed {
    log: SpeedLog,
    /// Time since the last frame that reached the screen.
    interval_ns: u64,
    gpu_ns: Vec<u64>,
    /// Whether the phone's screen is kept on.
    awake: bool,
}

impl Speed {
    pub(super) fn new(test: SpeedTest) -> Speed {
        Speed {
            log: SpeedLog::new(test),
            interval_ns: 0,
            gpu_ns: Vec::new(),
            awake: false,
        }
    }

    pub(super) fn draw_on(&self, out: &mut DrawList, screen: [u16; 2]) {
        let lines = self.log.lines();
        let top = i32::from(screen[1]) - panel_height(lines.len()) - MARGIN;
        draw_panel(out, &lines, MARGIN, top, DRAW_ID);
    }
}

impl<G: Game> GameRunner<G> {
    /// Tells the log about the sections the last tick started or ended, and writes the report after one ended.
    pub(super) fn speed_events(&mut self) {
        let Some(speed) = self.speed.as_mut() else {
            return;
        };
        let ended = speed.log.events(self.live.session().events());
        let awake = speed.log.measuring();
        if std::mem::replace(&mut speed.awake, awake) != awake {
            self.keep_awake();
        }
        if !ended {
            return;
        }
        let Some(speed) = self.speed.as_ref() else {
            return;
        };
        let message = match speed.log.write() {
            Ok(line) => format!("speed test {line}"),
            Err(e) => format!("speed test not written: {e:#}"),
        };
        println!("{message}");
        #[cfg(target_os = "android")]
        android_native::app::log_info(&message);
    }

    /// Keeps a phone's screen on for a game that wants it ([`Game::KEEP_AWAKE`]) and while a section is measured, and
    /// else lets it lock.
    pub(super) fn keep_awake(&self) {
        let on = G::KEEP_AWAKE || self.speed.as_ref().is_some_and(|speed| speed.awake);
        #[cfg(target_os = "ios")]
        if ios_native::scene::keep_awake(on) != Some(on) {
            eprintln!("the screen may turn itself off");
        }
        #[cfg(target_os = "android")]
        android_native::app::keep_awake(on);
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        let _ = on;
    }

    /// Counts the frame that began at `began`, `elapsed_ns` after the one before it.
    pub(super) fn speed_frame(&mut self, began: Instant, elapsed_ns: u64, shown: bool) {
        let (Some(speed), Some(g)) = (self.speed.as_mut(), self.gfx.as_mut()) else {
            return;
        };
        speed.interval_ns = speed.interval_ns.saturating_add(elapsed_ns);
        if !shown {
            return;
        }
        if speed.log.device.game.is_empty() {
            let hz = g
                .window
                .current_monitor()
                .and_then(|m| m.refresh_rate_millihertz());
            speed.log.device = SpeedDevice {
                game: G::NAME.into(),
                engine: game::repro::ENGINE_VERSION.into(),
                adapter: g.gpu.adapter_summary(),
                pixels: g.size,
                screen_hz: hz
                    .map(|mhz| (mhz + 500) / 1000)
                    .or(self.limits.fastest_hz()),
                optimized: !cfg!(debug_assertions),
            };
        }
        let screen_hz = speed.log.device.screen_hz.unwrap_or(60);
        g.composer.take_gpu_times(&g.gpu, &mut speed.gpu_ns);
        speed.log.frame(&SpeedFrame {
            interval_ns: std::mem::take(&mut speed.interval_ns),
            cpu_ns: nanos_since(began).saturating_sub(g.waited_ns),
            gpu_ns: &speed.gpu_ns,
            target_hz: self.limits.hz().unwrap_or(screen_hz),
            power: self.limits.power(),
            drawn: g.composer.detail().name(),
        });
        speed.gpu_ns.clear();
    }
}
