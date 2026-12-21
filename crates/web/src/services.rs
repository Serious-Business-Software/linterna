//! A registered game's host services in the browser: its store ([`GameEntry::store`](crate::GameEntry::store)) and
//! any other integration ([`GameEntry::services`](crate::GameEntry::services)).

use crate::saves::WebSaves;
use crate::settings::Storage;
use game::{ConfigError, Game};
use services::{Service, ServiceHost};
use store::{StoreBackend, StoreService};

/// Makes a game's store when the page starts it.
pub type StoreFn = fn() -> Box<dyn StoreBackend>;
/// Makes a game's other services when the page starts it.
pub type ServicesFn = fn() -> Vec<Box<dyn Service>>;

/// How to make the services of a game's entry. An entry is `Copy`, so it holds functions and not the services.
#[derive(Clone, Copy, Debug, Default)]
pub struct EntryServices {
    pub(crate) store: Option<StoreFn>,
    pub(crate) services: Option<ServicesFn>,
}

impl EntryServices {
    /// The services `G` plays with, by the rules of the desktop window
    /// ([`services_for`](runtime::services::services_for)). What the player bought is kept in `storage`, beside the
    /// game's saves.
    pub fn host<G: Game, S: Storage + Send + 'static>(
        self,
        storage: S,
    ) -> Result<Option<ServiceHost>, ConfigError> {
        let mut host = ServiceHost::new();
        for service in self.services.map_or_else(Vec::new, |make| make()) {
            host.add(service);
        }
        if let Some(backend) = self.store {
            let slots = WebSaves::new(storage, G::NAME);
            let store = StoreService::new(G::NAME, G::products(), backend(), slots);
            host.add(Box::new(store));
        }
        runtime::services::services_for::<G>(Some(host))
    }
}

/// The pretend store, for [`GameEntry::store`](crate::GameEntry::store): it takes no money, asks how each purchase
/// should end, and keeps its player in the page's `localStorage`. Browser builds are always optimized, so it is there
/// only with the `test-store` feature (`cargo xtask web <game> --test-store`); without it the shop is unavailable.
pub fn pretend<G: Game>() -> Box<dyn StoreBackend> {
    #[cfg(target_arch = "wasm32")]
    let slots = Some(crate::saves::on_page(G::NAME));
    #[cfg(not(target_arch = "wasm32"))]
    let slots = None::<game::save::MemoryStore>;
    store::pretend(slots, G::NAME)
}
