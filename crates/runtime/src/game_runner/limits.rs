//! What the device's heat and power saving, and the game's own choice, leave the window to draw. All of it is
//! presentation: the session never hears of it.

use super::{GameRunner, nanos_since};
use crate::drawing::{Forced, Governor};
use crate::pacer::{Pacer, pace};
use crate::power::{PowerState, PowerWatch, device};
use game::Game;
use std::time::Duration;
use web_time::{Instant, SystemTime};
use winit::event_loop::ControlFlow;

pub(super) struct Limits {
    power: PowerWatch,
    governor: Governor,
    forced: Forced,
    pacer: Pacer,
    /// The start of the pacer's time.
    started: Instant,
    /// The frames a second a phone draws now.
    hz: u32,
    /// When the app left the screen. The wall clock, since others stop while a phone sleeps.
    left: Option<SystemTime>,
}

/// Phones and tablets draw at a rate the engine picks; everything else at its screen's.
const PHONE: bool = cfg!(any(target_os = "ios", target_os = "android"));

/// The rate the screen shows when left alone, where the system says; the fastest it can show; and whether there is a
/// link to it (`pacer::pace`).
fn screen() -> (Option<u32>, u32, bool) {
    // An iPhone app shows no more than 60 unless its Info.plist asks.
    (cfg!(target_os = "ios").then_some(60), 60, false)
}

impl Limits {
    pub(super) fn new() -> Limits {
        let mut limits = Limits {
            power: PowerWatch::new(device()),
            governor: Governor::default(),
            forced: Forced::from_env(|key| std::env::var(key).ok()),
            pacer: Pacer::default(),
            started: Instant::now(),
            hz: 60,
            left: None,
        };
        limits.governor.advance(limits.power.state(), 0);
        limits
    }

    pub(super) fn power(&self) -> PowerState {
        self.power.state()
    }

    /// The frames a second a phone draws; `None` elsewhere.
    pub(super) fn hz(&self) -> Option<u32> {
        PHONE.then_some(self.hz)
    }

    pub(super) fn left_screen(&mut self) {
        self.left = Some(SystemTime::now());
    }

    pub(super) fn came_back(&mut self) {
        self.pacer.restart(nanos_since(self.started));
        let Some(left) = self.left.take() else {
            return;
        };
        let away = left.elapsed().unwrap_or_default().as_nanos();
        let state = self.power.read_now();
        self.governor
            .advance(state, u64::try_from(away).unwrap_or(u64::MAX));
    }
}

impl<G: Game> GameRunner<G> {
    /// Whether to draw now, or go back to sleep because something else woke the loop.
    pub(super) fn frame_due(&mut self) -> bool {
        let limits = &mut self.limits;
        limits.pacer.due(nanos_since(limits.started), false)
    }

    /// How to sleep until the next frame.
    pub(super) fn sleep(&self, now: Instant) -> ControlFlow {
        let Some(g) = self.gfx.as_ref() else {
            return ControlFlow::Poll;
        };
        match self.limits.pacer.sleep_until() {
            Some(at) if !g.is_hidden() => {
                ControlFlow::WaitUntil(self.limits.started + Duration::from_nanos(at))
            }
            _ => g.idle_flow(now, self.tick_period),
        }
    }

    /// Counts a frame's time and sets what the next frame draws.
    pub(super) fn limit_drawing(&mut self, elapsed_ns: u64) {
        let limits = &mut self.limits;
        let state = limits.power.advance(elapsed_ns);
        limits.governor.advance(state, elapsed_ns);
        let drawing = G::drawing(self.live.session().state());
        if PHONE {
            let (screen_hz, fastest_hz, link) = screen();
            limits.hz = limits.forced.hz(drawing, &limits.governor, fastest_hz);
            let now = nanos_since(limits.started);
            limits.pacer.set(pace(limits.hz, screen_hz, link), now);
        }
        if let Some(g) = self.gfx.as_mut() {
            g.composer
                .set_detail(limits.forced.detail(drawing, &limits.governor));
        }
    }
}
