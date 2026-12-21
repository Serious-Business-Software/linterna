//! The garden sample plays in the browser and sells through its page's store.

use samples::garden::{CLUB, FOOD, Garden, NIGHT};
use std::collections::BTreeMap;
use web::settings::Storage;

/// Storage that forgets everything.
struct Nowhere(BTreeMap<String, String>);

impl Storage for Nowhere {
    fn get(&self, key: &str) -> Result<Option<String>, String> {
        Ok(self.0.get(key).cloned())
    }

    fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        self.0.insert(key.into(), value.into());
        Ok(())
    }
}

#[test]
fn the_garden_is_a_browser_game_with_a_store() {
    assert!(web::GAMES.contains(&"garden"));
    assert_eq!(web::restart_overrides("garden", &[]), Ok(()));
    assert_eq!(web::launch_entry("garden", "play").ok(), None);
    let entry = web::built_in("garden").expect("the module has it");
    let page = Nowhere(BTreeMap::new());
    let mut services = entry
        .own_services()
        .host::<Garden, _>(page)
        .unwrap()
        .unwrap();
    for now_ms in 0..20 {
        services.next(now_ms);
    }
    let price = |product| services.text("store.price", product);
    assert_eq!(price(NIGHT).as_deref(), Some("$2.99"));
    assert_eq!(price(FOOD).as_deref(), Some("$0.99"));
    assert_eq!(price(CLUB).as_deref(), Some("$1.99"));
}
