//! The host services of a live game (HS): what a runner gives [`LiveSession`](crate::launch::LiveSession).

use game::save::MemoryStore;
use game::{ConfigError, Game};
use services::ServiceHost;
use social::{NoSocial, SocialService};
use store::{NoStore, StoreService};

/// The services `G` plays with, from those its builder was given. A game that sells things always gets a store, so
/// its `Purchases` always hears an answer: without one of its own, everything is unavailable. Checks the product
/// list; `None` when there is nothing to host. A game that sets `Game::SOCIAL` gets an answer to its `Social` the same way.
pub fn services_for<G: Game>(
    given: Option<ServiceHost>,
) -> Result<Option<ServiceHost>, ConfigError> {
    game::purchases::check::<G>()?;
    let mut host = given.unwrap_or_default();
    if !G::products().is_empty() && !host.has("store") {
        let slots = MemoryStore::default();
        host.add(Box::new(StoreService::new(
            G::NAME,
            G::products(),
            NoStore,
            slots,
        )));
    }
    if G::SOCIAL && !host.has("social") {
        host.add(Box::new(SocialService::new(G::score_tables(), NoSocial)));
    }
    Ok((!host.is_empty()).then_some(host))
}

/// Milliseconds since 1970 by the device's clock.
pub fn now_ms() -> u64 {
    web_time::SystemTime::now()
        .duration_since(web_time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}
