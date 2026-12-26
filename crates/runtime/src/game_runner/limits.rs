//! What the device's heat and power saving, and the game's own choice, leave the window to draw. All of it is
//! presentation: the session never hears of it.

use super::{GameRunner, nanos_since};
use crate::drawing::{Forced, Governor};
#[cfg(target_os = "ios")]
use crate::pacer::{Pace, link_range};
use crate::pacer::{Pacer, PhoneScreen, ScreenWatch, Told, pace};
use crate::power::{PowerState, PowerWatch, device};
use game::Game;
use std::time::Duration;
use web_time::{Instant, SystemTime};
use winit::event_loop::ControlFlow;

/// What the platform is told: see [`Told`].
#[cfg(target_os = "ios")]
type Tell = Pace;
#[cfg(not(target_os = "ios"))]
type Tell = u32;

pub(super) struct Limits {
    power: PowerWatch,
    governor: Governor,
    forced: Forced,
    pacer: Pacer,
    /// The start of the pacer's time.
    started: Instant,
    /// The frames a second a phone draws now, and what the platform was last told.
    hz: u32,
    told: Told<Tell>,
    screen: ScreenWatch,
    /// When the app left the screen. The wall clock, since others stop while a phone sleeps.
    left: Option<SystemTime>,
}

/// Phones and tablets draw at a rate the engine picks; everything else at its screen's.
const PHONE: bool = cfg!(any(target_os = "ios", target_os = "android"));

/// What the phone's screen does now.
fn phone_screen() -> PhoneScreen {
    #[cfg(target_os = "android")]
    return PhoneScreen::from_rates(android_native::screen::refresh());
    #[cfg(target_os = "ios")]
    return PhoneScreen::apple(
        ios_native::display_link::fastest_rate(),
        ios_native::display_link::may_pass_60(),
    );
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    PhoneScreen::from_rates(None)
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
            told: Told::default(),
            screen: ScreenWatch::new(phone_screen()),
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

    /// The phone's fastest rate, where the system says; `None` elsewhere.
    pub(super) fn fastest_hz(&self) -> Option<u32> {
        let screen = self.screen.screen();
        screen.now_hz.map(|_| screen.fastest_hz)
    }

    /// A frame ended.
    pub(super) fn drew(&mut self) {
        self.pacer.drew(nanos_since(self.started));
    }

    /// The window's size, insets or fold changed, and it may be on another screen: a folding phone has two.
    pub(super) fn window_changed(&mut self) {
        self.pacer.hurry();
        self.screen.look_again();
    }

    pub(super) fn left_screen(&mut self) {
        self.left = Some(SystemTime::now());
    }

    pub(super) fn came_back(&mut self) {
        self.pacer.restart(nanos_since(self.started));
        // Android gives the app a new window, which has not been told.
        self.told.new_window();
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
        #[cfg(target_os = "ios")]
        let pulse = ios_native::display_link::take_pulse();
        #[cfg(not(target_os = "ios"))]
        let pulse = false;
        let had = limits.pacer.lost_link();
        let due = limits.pacer.due(nanos_since(limits.started), pulse);
        if limits.pacer.lost_link() && !had {
            eprintln!("the screen's link stopped; drawing by the clock");
        }
        due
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
            let screen = limits.screen.advance(elapsed_ns, phone_screen);
            let forced = limits.forced;
            limits.hz = forced.hz(drawing, &limits.governor, screen.fastest_hz);
            let now = nanos_since(limits.started);
            let pace = pace(limits.hz, screen.now_hz, screen.link);
            limits.pacer.set(pace, now);
            #[cfg(target_os = "ios")]
            if matches!(pace, Pace::Link(_)) && ios_native::display_link::on_another_screen() {
                limits.told.new_window();
            }
            #[cfg(target_os = "ios")]
            if limits.told.tell(pace) {
                match pace {
                    Pace::Link(hz) => {
                        let running = ios_native::display_link::run(link_range(hz));
                        eprintln!("asked for {hz} frames a second: {running}");
                    }
                    _ => ios_native::display_link::pause(),
                }
            }
        }
        if let Some(g) = self.gfx.as_mut() {
            #[cfg(target_os = "android")]
            if limits.told.tell(limits.hz) {
                let heard = android_native::screen::ask_rate(&g.window, limits.hz);
                let line = format!("asked for {} frames a second: {heard}", limits.hz);
                android_native::app::log_info(&line);
            }
            g.composer
                .set_detail(limits.forced.detail(drawing, &limits.governor));
        }
    }
}
