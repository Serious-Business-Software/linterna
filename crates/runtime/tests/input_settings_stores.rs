//! The file and memory stores share the settings codec and never lose the saved document.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use runtime::input::{
    Binding, BindingProfile, ControlsSettings, ControlsStore, DigitalSource, FileStore, KeyCode,
    MemoryStore, PlayerBindings,
};

fn scratch() -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "linterna-i6-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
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
fn the_memory_store_reads_and_writes_the_shared_codec() {
    let mut store = MemoryStore::new();
    let (loaded, diagnostics) = store.load().unwrap();
    assert!(loaded.is_empty());
    assert!(diagnostics.is_empty());
    assert_eq!(store.text(), "");
    store.save(&settings()).unwrap();
    assert_eq!(store.text(), settings().encode());
    let (loaded, diagnostics) = store.load().unwrap();
    assert_eq!(loaded, settings());
    assert!(diagnostics.is_empty());
    store.fail_writes(true);
    assert!(store.save(&ControlsSettings::default()).is_err());
    assert_eq!(store.text(), settings().encode());
    store.fail_writes(false);
    store.save(&ControlsSettings::default()).unwrap();
    assert_eq!(store.text(), "{}");
    let (loaded, diagnostics) = MemoryStore::from_text("{oops").load().unwrap();
    assert!(loaded.is_empty());
    assert_eq!(
        diagnostics
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        ["document"]
    );
}

#[test]
fn a_missing_file_reads_as_empty_settings() {
    let dir = scratch();
    let path = dir.join("controls.json");
    let store = FileStore::new(&path);
    assert_eq!(store.path(), path.as_path());
    let (loaded, diagnostics) = store.load().unwrap();
    assert!(loaded.is_empty());
    assert!(diagnostics.is_empty());
    assert!(!path.exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_file_store_replaces_its_file_atomically() {
    let dir = scratch();
    let path = dir.join("nested").join("controls.json");
    let mut store = FileStore::new(&path);
    store.save(&settings()).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), settings().encode());
    let mut names: Vec<String> = std::fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["controls.json"]);
    let (loaded, diagnostics) = store.load().unwrap();
    assert_eq!(loaded, settings());
    assert!(diagnostics.is_empty());
    store.save(&ControlsSettings::default()).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{}");
    std::fs::write(
        &path,
        "{\"pong\":{\"version\":9,\"overrides\":[{},{},{},{}]}}",
    )
    .unwrap();
    let (loaded, diagnostics) = store.load().unwrap();
    assert!(loaded.is_empty());
    assert_eq!(diagnostics.len(), 1);
    store.save(&settings()).unwrap();
    assert_eq!(store.load().unwrap().0, settings());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_failed_file_save_keeps_the_previous_document() {
    let dir = scratch();
    let path = dir.join("controls.json");
    let mut store = FileStore::new(&path);
    store.save(&settings()).unwrap();
    let temp = dir.join("controls.json.tmp");
    std::fs::create_dir(&temp).unwrap();
    assert!(store.save(&ControlsSettings::default()).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), settings().encode());
    assert_eq!(store.load().unwrap().0, settings());
    std::fs::remove_dir(&temp).unwrap();
    store.save(&ControlsSettings::default()).unwrap();
    assert_eq!(store.load().unwrap().0, ControlsSettings::default());
    std::fs::remove_dir_all(&dir).unwrap();
}
