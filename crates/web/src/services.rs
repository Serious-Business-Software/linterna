//! A registered game's host services in the browser: its store ([`GameEntry::store`](crate::GameEntry::store)),
//! its leaderboards ([`GameEntry::social`](crate::GameEntry::social)) and any other integration ([`GameEntry::services`](crate::GameEntry::services)).

use crate::saves::WebSaves;
use crate::settings::Storage;
use game::{ConfigError, Game};
use services::{Service, ServiceHost};
use social::{SocialBackend, SocialService};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use store::{StoreBackend, StoreService};

/// Makes a game's store when the page starts it.
pub type StoreFn = fn() -> Box<dyn StoreBackend>;
/// Makes what a game's scores and achievements are sent to when the page starts it.
pub type SocialFn = fn() -> Box<dyn SocialBackend>;
/// Makes a game's other services when the page starts it.
pub type ServicesFn = fn() -> Vec<Box<dyn Service>>;

/// How to make the services of a game's entry. An entry is `Copy`, so it holds functions and not the services.
#[derive(Clone, Copy, Debug, Default)]
pub struct EntryServices {
    pub(crate) store: Option<StoreFn>,
    pub(crate) social: Option<SocialFn>,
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
        let storage = Arc::new(Mutex::new(storage));
        let mut host = ServiceHost::new();
        for service in self.services.map_or_else(Vec::new, |make| make()) {
            host.add(service);
        }
        if let Some(backend) = self.store {
            let slots = WebSaves::new(Shared(Arc::clone(&storage)), G::NAME);
            let store = StoreService::new(G::NAME, G::products(), backend(), slots);
            host.add(Box::new(store));
        }
        if let Some(backend) = self.social.filter(|_| G::SOCIAL) {
            let slots = WebSaves::new(Shared(storage), G::NAME);
            let social = SocialService::new(G::score_tables(), backend());
            host.add(Box::new(social.sending(G::NAME, G::achievements(), slots)));
        }
        runtime::services::services_for::<G>(Some(host))
    }
}

/// One storage for every service of a page.
struct Shared<S>(Arc<Mutex<S>>);

impl<S> Shared<S> {
    fn page(&self) -> MutexGuard<'_, S> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl<S: Storage> Storage for Shared<S> {
    fn get(&self, key: &str) -> Result<Option<String>, String> {
        self.page().get(key)
    }

    fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        self.page().set(key, value)
    }

    fn remove(&mut self, key: &str) -> Result<bool, String> {
        self.page().remove(key)
    }

    fn keys(&self) -> Result<Vec<String>, String> {
        self.page().keys()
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

/// What the page says over a game whose shop is the pretend store. The release command looks for these words in a
/// built module (`devtools::web::PRETEND_STORE_BANNER`), so they are in it only with the `test-store` feature.
#[cfg(all(target_arch = "wasm32", feature = "test-store"))]
const BANNER: &str = "Pretend store: nothing here costs money";

/// Puts [`BANNER`] at the top of the page, above the game and out of the pointer's way.
#[cfg(all(target_arch = "wasm32", feature = "test-store"))]
pub(crate) fn show_banner() {
    let style = "position:fixed;top:0;left:0;right:0;z-index:2147483647;pointer-events:none;text-align:center;\
        font:bold 14px/28px system-ui,sans-serif;color:#000;background:#ffd84a";
    let document = web_sys::window().and_then(|w| w.document());
    let body = document.as_ref().and_then(web_sys::Document::body);
    let banner = document.and_then(|d| d.create_element("div").ok());
    if let (Some(body), Some(banner)) = (body, banner) {
        banner.set_text_content(Some(BANNER));
        let _ = banner.set_attribute("style", style);
        let _ = body.append_child(&banner);
    }
}
