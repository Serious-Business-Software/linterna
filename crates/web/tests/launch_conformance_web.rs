//! The launch conformance suite on the web store: `WebProfile` over browser storage, here an in-memory copy whose
//! reads and writes can be made to fail as a blocked or full `localStorage` does (E4 rule 18).

use runtime::launch::ProfileStore;
use runtime::launch::conformance::{self, ConformanceHost, Fault};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use web::launch::{WebProfile, profile_key};
use web::settings::Storage;

#[derive(Default)]
struct Backing {
    items: BTreeMap<String, String>,
    /// The bytes behind each text `put_raw` stored, so `asides` reports what the suite put (a page holds only
    /// strings: bytes that are not UTF-8 become replacement characters, still not a profile).
    originals: BTreeMap<String, Vec<u8>>,
    fault: Option<Fault>,
}

/// Storage handles sharing one backing, as every `localStorage` handle on a page does.
#[derive(Clone, Default)]
struct Page(Rc<RefCell<Backing>>);

impl Storage for Page {
    fn get(&self, key: &str) -> Result<Option<String>, String> {
        let backing = self.0.borrow();
        match backing.fault {
            Some(Fault::FailLoad) => Err("storage is blocked".into()),
            _ => Ok(backing.items.get(key).cloned()),
        }
    }

    fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        let mut backing = self.0.borrow_mut();
        match backing.fault {
            Some(Fault::FailSave) => return Err("quota exceeded".into()),
            Some(Fault::FailAside) if key.contains(".unreadable") => {
                return Err("quota exceeded".into());
            }
            _ => {}
        }
        backing.items.insert(key.to_string(), value.to_string());
        Ok(())
    }
}

impl ConformanceHost for Page {
    type Store = WebProfile<Page>;

    fn open(&mut self, game: &str) -> WebProfile<Page> {
        WebProfile::new(self.clone(), game)
    }

    fn reset(&mut self) {
        *self.0.borrow_mut() = Backing::default();
    }

    fn raw(&self, game: &str) -> Option<Vec<u8>> {
        let backing = self.0.borrow();
        let text = backing.items.get(&profile_key(game))?;
        (!text.is_empty()).then(|| text.clone().into_bytes())
    }

    fn put_raw(&mut self, game: &str, bytes: &[u8]) {
        let text = String::from_utf8_lossy(bytes).into_owned();
        let mut backing = self.0.borrow_mut();
        backing.originals.insert(text.clone(), bytes.to_vec());
        backing.items.insert(profile_key(game), text);
    }

    fn asides(&self, game: &str) -> Vec<Vec<u8>> {
        let store = WebProfile::new(self.clone(), game);
        let backing = self.0.borrow();
        (1..)
            .map_while(|n| backing.items.get(&store.aside_key(n)))
            .map(|text| {
                (backing.originals.get(text).cloned()).unwrap_or_else(|| text.clone().into_bytes())
            })
            .collect()
    }

    fn fault(&mut self, fault: Fault) {
        self.0.borrow_mut().fault = (fault != Fault::None).then_some(fault);
    }
}

#[test]
fn web_profiles_pass_the_launch_conformance_suite() {
    conformance::all(&mut Page::default());
}

#[test]
fn keys_are_per_game_and_set_asides_never_replace_older_ones() {
    assert_eq!(profile_key("kat"), "linterna.profile.kat");
    let page = Page::default();
    let mut store = WebProfile::new(page.clone(), "kat");
    assert_eq!(store.load(), Ok(None));
    store.save("first").unwrap();
    store.set_aside().unwrap();
    assert_eq!(store.load(), Ok(None), "an emptied key is nothing saved");
    store.save("second").unwrap();
    store.set_aside().unwrap();
    store.set_aside().unwrap();
    let items = page.0.borrow().items.clone();
    assert_eq!(items["linterna.profile.kat.unreadable"], "first");
    assert_eq!(items["linterna.profile.kat.unreadable-2"], "second");
    assert!(!items.contains_key("linterna.profile.kat.unreadable-3"));
    assert_eq!(items["linterna.profile.kat"], "");
    assert_eq!(WebProfile::new(page, "pong").load(), Ok(None));
}

#[test]
fn a_full_storage_keeps_the_unreadable_save_where_it_is() {
    let mut page = Page::default();
    let mut store = WebProfile::new(page.clone(), "kat");
    store.save("{broken").unwrap();
    page.fault(Fault::FailAside);
    assert!(store.set_aside().is_err());
    page.fault(Fault::None);
    assert_eq!(store.load(), Ok(Some(Ok("{broken".to_string()))));
    page.fault(Fault::FailLoad);
    assert!(store.load().is_err());
}
