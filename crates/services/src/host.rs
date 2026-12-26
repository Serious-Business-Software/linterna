use crate::{Service, Sheet};
use game::progress::Report;
use game::signal::{ASK, ServiceText, SignalBook};
use game::{Event, Signal};
use std::collections::VecDeque;

/// The services of one running game. A runner gives it each tick's events, takes at most one signal for the next
/// tick's inputs, and tells it when a session starts or jumps to another point. Playback has none.
#[derive(Default)]
pub struct ServiceHost {
    services: Vec<Box<dyn Service>>,
    /// The last value of every state signal the game was given.
    book: SignalBook,
    /// What a session that just started still has to hear.
    retell: VecDeque<Signal>,
    /// The time services are told. It goes on from here when the device's clock is set back.
    now_ms: u64,
    /// What the device's clock said last.
    clock_ms: u64,
    /// The service to ask first, the one after the last that spoke, so that none keeps another from being heard.
    turn: usize,
}

impl ServiceHost {
    /// No services: every request is ignored and nothing is ever answered.
    pub fn new() -> ServiceHost {
        ServiceHost::default()
    }

    /// Adds a service. One with a name that is already there is replaced.
    pub fn add(&mut self, service: Box<dyn Service>) {
        self.services.retain(|s| s.name() != service.name());
        self.services.push(service);
    }

    /// Whether there are no services, so a runner can skip the work.
    pub fn is_empty(&self) -> bool {
        self.services.is_empty()
    }

    /// Whether there is a service with this name.
    pub fn has(&self, name: &str) -> bool {
        self.services.iter().any(|s| s.name() == name)
    }

    /// The game's state is not the one the last signals went to: a session started, a save was loaded or the
    /// timeline was moved. Everything known is said again, starting on the next tick.
    pub fn restarted(&mut self) {
        self.retell = self.book.retell().collect();
    }

    /// The app is back in the foreground.
    pub fn resumed(&mut self, now_ms: u64) {
        let now_ms = self.at(now_ms);
        self.services.iter_mut().for_each(|s| s.resumed(now_ms));
    }

    /// The question to put over the game now: the first service's that has one.
    pub fn sheet(&self) -> Option<Sheet> {
        self.services.iter().find_map(|s| s.sheet())
    }

    /// The player pressed the button at `choice` in that question.
    pub fn choose(&mut self, choice: usize) {
        if let Some(service) = self.services.iter_mut().find(|s| s.sheet().is_some()) {
            service.choose(choice);
        }
    }

    /// What went wrong since the last call, for the developer's log, each line starting with the service's name.
    pub fn problems(&mut self) -> Vec<String> {
        let mut all = Vec::new();
        for service in &mut self.services {
            let name = service.name();
            all.extend(service.problems().iter().map(|p| format!("{name}: {p}")));
        }
        all
    }

    fn at(&mut self, now_ms: u64) -> u64 {
        self.now_ms += now_ms.saturating_sub(self.clock_ms);
        self.clock_ms = now_ms;
        self.now_ms
    }

    /// Hands each request among a tick's events to the service it names, and each achievement and score to every
    /// service. A request that names no service is ignored.
    pub fn events(&mut self, events: &[Event], now_ms: u64) {
        let now_ms = self.at(now_ms);
        for event in events {
            if let Some(service) = event.kind.strip_prefix(ASK).and_then(owner)
                && let Some(s) = self.services.iter_mut().find(|s| s.name() == service)
            {
                s.handle(event, now_ms);
            }
            if let Some(report) = Report::from_event(event) {
                self.services
                    .iter_mut()
                    .for_each(|s| s.report(report, now_ms));
            }
        }
    }

    /// The signal for the next tick's inputs. Services take turns, one signal a tick.
    pub fn next(&mut self, now_ms: u64) -> Option<Signal> {
        if let Some(signal) = self.retell.pop_front() {
            return Some(signal);
        }
        let now_ms = self.at(now_ms);
        let count = self.services.len();
        let mut order = (0..count).map(|i| (self.turn + i) % count);
        let (spoke, signal) = order.find_map(|i| Some((i, self.services[i].poll(now_ms)?)))?;
        self.turn = spoke + 1;
        self.book.note(signal);
        Some(signal)
    }

    /// Screen-only text from the service `key` starts with, such as `store.price`.
    pub fn text(&self, key: &str, id: u32) -> Option<String> {
        let service = owner(key)?;
        self.services
            .iter()
            .find(|s| s.name() == service)?
            .text(key, id)
    }
}

impl ServiceText for ServiceHost {
    fn text(&self, key: &str, id: u32) -> Option<String> {
        ServiceHost::text(self, key, id)
    }
}

/// `store` for `store` and `store.buy`.
fn owner(name: &str) -> Option<&str> {
    name.split('.').next().filter(|name| !name.is_empty())
}
