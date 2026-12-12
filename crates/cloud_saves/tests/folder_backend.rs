//! The folder backend passes the conformance suite with locks and, as a folder a sync tool copies, without them;
//! a crashed writer's old lock is cleared, a fresh one makes a write wait and then give up, and a sync runs
//! through it between two devices.

mod support;

use cloud_saves::conformance::check;
use cloud_saves::{CloudBackend, CloudError, Expect, FolderBackend, STALE_LOCK, save_meta, sync};
use game::save::{MemoryStore, SaveStore, SharedStore};
use std::path::PathBuf;
use std::time::{Duration, SystemTime};
use support::save_at;

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("linterna-folder-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_locked_folder_conforms() {
    let root = scratch("locked");
    let notes = check(
        |_| (FolderBackend::new(&root), FolderBackend::new(&root)),
        |game| {
            let _ = std::fs::remove_dir_all(root.join(game));
        },
    )
    .unwrap();
    assert!(notes.iter().all(|n| !n.contains("skipped")), "{notes:?}");
    assert!(std::fs::read_dir(&root).unwrap().next().is_none());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_synced_folder_conforms_without_conditional_writes() {
    let root = scratch("synced");
    let backend = FolderBackend::synced(&root);
    assert!(!backend.capabilities().conditional_writes);
    let notes = check(
        |_| (FolderBackend::synced(&root), FolderBackend::synced(&root)),
        |_| {},
    )
    .unwrap();
    assert!(notes.contains(&"conditional uploads: skipped, no conditional writes".to_string()));
    assert!(backend.id().starts_with("folder:"));
    assert_eq!(backend.id(), FolderBackend::new(&root).id());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn an_old_lock_is_cleared_and_a_fresh_one_waits() {
    let root = scratch("locks");
    let mut folder = FolderBackend::new(&root);
    let text = save_at(5, 1);
    let meta = save_meta("hiker", &text).unwrap();
    std::fs::create_dir_all(root.join("hiker")).unwrap();
    let lock = root.join("hiker/quick.lock");
    let file = std::fs::File::create(&lock).unwrap();
    file.set_modified(SystemTime::now() - STALE_LOCK - Duration::from_secs(5))
        .unwrap();
    drop(file);
    folder
        .upload("hiker", "quick", text.as_bytes(), &meta, &Expect::Absent)
        .unwrap();
    assert!(!lock.exists());

    std::fs::File::create(&lock).unwrap();
    let blocked = folder.upload("hiker", "auto", text.as_bytes(), &meta, &Expect::Absent);
    assert!(
        blocked.is_ok(),
        "another slot's lock does not block: {blocked:?}"
    );
    let current = folder.download("hiker", "quick").unwrap().unwrap().0;
    let waited = folder.upload(
        "hiker",
        "quick",
        text.as_bytes(),
        &meta,
        &Expect::Version(current.version),
    );
    assert!(
        matches!(waited, Err(CloudError::Unavailable(_))),
        "{waited:?}"
    );
    assert!(lock.exists());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn two_devices_sync_through_a_folder() {
    let root = scratch("sync");
    let (phone, laptop) = (
        SharedStore::new(MemoryStore::default()),
        SharedStore::new(MemoryStore::default()),
    );
    let text = save_at(30, 7);
    phone.clone().write("quick", &text).unwrap();
    assert_eq!(
        sync("hiker", &phone, &mut FolderBackend::new(&root), 1).uploaded,
        ["quick"]
    );
    assert_eq!(
        sync("hiker", &laptop, &mut FolderBackend::new(&root), 1).downloaded,
        ["quick"]
    );
    assert_eq!(laptop.read("quick").unwrap(), Some(text));
    std::fs::remove_dir_all(&root).unwrap();
}
