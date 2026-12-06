//! The browser settings adapter keeps one localStorage entry and survives storage failures.

use std::collections::BTreeMap;

use runtime::input::{
    Binding, BindingProfile, ControlsSettings, ControlsStore, DigitalSource, KeyCode,
    PlayerBindings, StoreError,
};
use web::settings::{CONTROLS_KEY, Storage, WebSettings};

#[derive(Default)]
struct FakeStorage {
    entries: BTreeMap<String, String>,
    fail_reads: bool,
    fail_writes: bool,
    writes: usize,
}

impl Storage for FakeStorage {
    fn get(&self, key: &str) -> Result<Option<String>, String> {
        if self.fail_reads {
            return Err("storage is unavailable".into());
        }
        Ok(self.entries.get(key).cloned())
    }

    fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        self.writes += 1;
        if self.fail_writes {
            return Err("quota exceeded".into());
        }
        self.entries.insert(key.to_owned(), value.to_owned());
        Ok(())
    }
}

fn settings() -> ControlsSettings {
    let mut overrides: [PlayerBindings; 4] = Default::default();
    overrides[0].insert(
        "action".into(),
        Binding::Button(vec![DigitalSource::Key(KeyCode::KeyE)]),
    );
    let mut settings = ControlsSettings::default();
    settings.insert(
        "pong",
        BindingProfile {
            version: 1,
            overrides,
        },
    );
    settings
}

#[test]
fn an_empty_browser_reads_as_default_settings() {
    let store = WebSettings::new(FakeStorage::default());
    let (loaded, diagnostics) = store.load().unwrap();
    assert!(loaded.is_empty());
    assert!(diagnostics.is_empty());
    assert_eq!(store.storage().writes, 0);
}

#[test]
fn saving_writes_one_entry_and_reads_back() {
    let mut store = WebSettings::new(FakeStorage::default());
    store.save(&settings()).unwrap();
    assert_eq!(store.storage().writes, 1);
    assert_eq!(
        store.storage().entries.get(CONTROLS_KEY),
        Some(&settings().encode())
    );
    let (loaded, diagnostics) = store.load().unwrap();
    assert_eq!(loaded, settings());
    assert!(diagnostics.is_empty());
    store.save(&ControlsSettings::default()).unwrap();
    assert_eq!(
        store
            .storage()
            .entries
            .get(CONTROLS_KEY)
            .map(String::as_str),
        Some("{}")
    );
    assert_eq!(store.storage().entries.len(), 1);
}

#[test]
fn other_entries_and_damaged_settings_are_left_alone() {
    let mut storage = FakeStorage::default();
    storage.entries.insert("unrelated".into(), "keep me".into());
    storage
        .entries
        .insert(CONTROLS_KEY.into(), "{\"pong\":".into());
    let mut store = WebSettings::new(storage);
    let (loaded, diagnostics) = store.load().unwrap();
    assert!(loaded.is_empty());
    assert_eq!(
        diagnostics
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        ["document"]
    );
    store.save(&settings()).unwrap();
    assert_eq!(
        store.storage().entries.get("unrelated").map(String::as_str),
        Some("keep me")
    );
    assert_eq!(store.load().unwrap().0, settings());
}

#[test]
fn storage_failures_are_reported_and_keep_the_saved_document() {
    let mut store = WebSettings::new(FakeStorage::default());
    store.save(&settings()).unwrap();
    store.storage_mut().fail_writes = true;
    assert!(matches!(
        store.save(&ControlsSettings::default()),
        Err(StoreError::Write(_))
    ));
    assert_eq!(store.load().unwrap().0, settings());
    store.storage_mut().fail_writes = false;
    store.storage_mut().fail_reads = true;
    assert!(matches!(store.load(), Err(StoreError::Read(_))));
    store.storage_mut().fail_reads = false;
    assert_eq!(store.load().unwrap().0, settings());
}
