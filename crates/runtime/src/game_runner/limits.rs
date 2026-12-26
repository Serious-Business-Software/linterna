//! What the device's heat and power saving, and the game's own choice, leave the window to draw. All of it is
//! presentation: the session never hears of it.

use super::GameRunner;
use crate::drawing::{Forced, Governor};
use crate::power::{PowerState, PowerWatch, device};
use game::Game;
use web_time::SystemTime;

pub(super) struct Limits {
    power: PowerWatch,
    governor: Governor,
    forced: Forced,
    /// When the app left the screen. The wall clock, since others stop while a phone sleeps.
    left: Option<SystemTime>,
}

impl Limits {
    pub(super) fn new() -> Limits {
        let mut limits = Limits {
            power: PowerWatch::new(device()),
            governor: Governor::default(),
            forced: Forced::from_env(|key| std::env::var(key).ok()),
            left: None,
        };
        limits.governor.advance(limits.power.state(), 0);
        limits
    }

    pub(super) fn power(&self) -> PowerState {
        self.power.state()
    }

    pub(super) fn left_screen(&mut self) {
        self.left = Some(SystemTime::now());
    }

    pub(super) fn came_back(&mut self) {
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
    /// Counts a frame's time and sets what the next frame draws.
    pub(super) fn limit_drawing(&mut self, elapsed_ns: u64) {
        let limits = &mut self.limits;
        let state = limits.power.advance(elapsed_ns);
        limits.governor.advance(state, elapsed_ns);
        let drawing = G::drawing(self.live.session().state());
        if let Some(g) = self.gfx.as_mut() {
            g.composer
                .set_detail(limits.forced.detail(drawing, &limits.governor));
        }
    }
}
