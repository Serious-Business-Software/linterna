#![forbid(unsafe_code)]
//! Host services (HS): how a game reaches something outside its own simulation, such as a store or an account.
//!
//! A tick asks with `TickCtx::ask("ask.store.buy", ..)`. The host hands the event to the [`Service`] named
//! `store`, which does the work without blocking, and gives the game at most one answer a tick as
//! `Inputs::signal`. Inputs are recorded, so a replay hears the same answers and needs no services.
//!
//! An integration is one type that implements [`Service`], in any crate; [`conformance::check`] tests it.

pub mod conformance;
mod host;
mod link;
mod mail;
mod retry;

pub use host::ServiceHost;
pub use link::Link;
pub use mail::Mail;
pub use retry::Retry;

use game::progress::Report;
use game::{Event, Signal};

/// A question a service puts over the game, for one that has no screen of its own, such as the pretend store. The
/// host draws it, keeps the player's input from the game while it is up, and reports the choice.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sheet {
    pub title: String,
    pub lines: Vec<String>,
    /// The buttons, at least one.
    pub choices: Vec<String>,
}

/// One integration. The host calls every method on its frame thread, so none may block: start work on a thread or
/// with a callback, and report it from [`Service::poll`].
pub trait Service: Send {
    /// The name requests are addressed to: `store` gets `ask.store` and everything that starts with `ask.store.`.
    /// Lower-case letters, digits and `_`.
    fn name(&self) -> &'static str;

    /// A request the game made on the tick that just ran. `now_ms` is the time in milliseconds since 1970, which
    /// never goes back while the game runs.
    fn handle(&mut self, event: &Event, now_ms: u64);

    /// An achievement or a score the game reported on the tick that just ran. Every service hears each one, whatever
    /// its name; the device's own record keeps them too.
    fn report(&mut self, report: Report, now_ms: u64) {
        let _ = (report, now_ms);
    }

    /// The next answer, or `None` when there is nothing to say now. A service that keeps a status
    /// (`SignalKind::status`) says it as 0 first, then its other state, then the status it has reached; and it says
    /// new state before the news of what changed it. The host remembers state and repeats it to a session that
    /// starts later, so a service says each thing once.
    fn poll(&mut self, now_ms: u64) -> Option<Signal>;

    /// The app is back in the foreground, where the player may have done something elsewhere, such as cancelling a
    /// subscription.
    fn resumed(&mut self, now_ms: u64) {
        let _ = now_ms;
    }

    /// The question to put over the game now, if there is one.
    fn sheet(&self) -> Option<Sheet> {
        None
    }

    /// The player pressed the button at `choice` in the sheet that is up.
    fn choose(&mut self, choice: usize) {
        let _ = choice;
    }

    /// What went wrong since the last call, for the developer's log. The player never sees it.
    fn problems(&mut self) -> Vec<String> {
        Vec::new()
    }

    /// Text for the screen only, such as a price in the player's currency. It never reaches a tick, a save or a
    /// replay. `key` starts with the service's name, as in `store.price`.
    fn text(&self, key: &str, id: u32) -> Option<String> {
        let _ = (key, id);
        None
    }
}
