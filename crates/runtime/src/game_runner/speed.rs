//! The window's side of a speed test: what each frame cost, given to the log, and the numbers on the screen.

use super::{GameRunner, nanos_since};
use crate::overlay::{draw_panel, panel_height};
use crate::power::{PowerWatch, device};
use crate::speed_test::{SpeedDevice, SpeedFrame, SpeedLog, SpeedTest};
use game::{DrawList, Game};
use web_time::Instant;

/// The first draw id of the panel, below the debug overlay's.
const DRAW_ID: u32 = 0x7eff_0000;
const MARGIN: i32 = 8;

pub(super) struct Speed {
    log: SpeedLog,
    power: PowerWatch,
    /// Time since the last frame that reached the screen.
    interval_ns: u64,
    gpu_ns: Vec<u64>,
}

impl Speed {
    pub(super) fn new(test: SpeedTest) -> Speed {
        Speed {
            log: SpeedLog::new(test),
            power: PowerWatch::new(device()),
            interval_ns: 0,
            gpu_ns: Vec::new(),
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
        if !speed.log.events(self.live.session().events()) {
            return;
        }
        let message = match speed.log.write() {
            Ok(line) => format!("speed test {line}"),
            Err(e) => format!("speed test not written: {e:#}"),
        };
        println!("{message}");
        #[cfg(target_os = "android")]
        android_native::app::log_info(&message);
    }

    /// Counts the frame that began at `began`, `elapsed_ns` after the one before it.
    pub(super) fn speed_frame(&mut self, began: Instant, elapsed_ns: u64, shown: bool) {
        let (Some(speed), Some(g)) = (self.speed.as_mut(), self.gfx.as_mut()) else {
            return;
        };
        speed.interval_ns = speed.interval_ns.saturating_add(elapsed_ns);
        let power = speed.power.advance(elapsed_ns);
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
                screen_hz: hz.map(|mhz| (mhz + 500) / 1000),
                optimized: !cfg!(debug_assertions),
            };
        }
        let phone = cfg!(any(target_os = "ios", target_os = "android"));
        let screen_hz = speed.log.device.screen_hz.unwrap_or(60);
        g.composer.take_gpu_times(&g.gpu, &mut speed.gpu_ns);
        speed.log.frame(&SpeedFrame {
            interval_ns: std::mem::take(&mut speed.interval_ns),
            cpu_ns: nanos_since(began).saturating_sub(g.waited_ns),
            gpu_ns: &speed.gpu_ns,
            target_hz: if phone { screen_hz.min(60) } else { screen_hz },
            power,
            drawn: match g.composer.quality() {
                game::render::Quality::Full => "full",
                game::render::Quality::Reduced => "reduced",
            },
        });
        speed.gpu_ns.clear();
    }
}
