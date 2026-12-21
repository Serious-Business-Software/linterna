//! A save that sync replaces is kept as a conflict copy even when every other copy of the slot is newer, as when a
//! device's clock is behind: the cap makes room by dropping one of the others.

mod support;

use cloud_saves::{MAX_COPIES, MemoryBackend, SyncReport, sync};
use game::save::{MemoryStore, SaveStore, Saves, SharedStore, conflict_name, sealed_hash};
use support::{Hiker, save_at};

type Store = SharedStore<MemoryStore>;

fn store() -> Store {
    SharedStore::new(MemoryStore::default())
}

fn put(store: &Store, slot: &str, text: &str) {
    store.clone().write(slot, text).unwrap();
}

fn go(store: &Store, cloud: &MemoryBackend) -> SyncReport {
    sync("hiker", store, &mut cloud.clone(), 10_000)
}

fn copy_name(text: &str, saved_at_ms: u64) -> String {
    conflict_name("quick", saved_at_ms, sealed_hash(text).unwrap())
}

/// A phone in step with the cloud that holds as many conflict copies as are kept, from 5, 6 and 7 seconds.
fn phone_with_copies(cloud: &MemoryBackend) -> Store {
    let phone = store();
    put(&phone, "quick", &save_at(1, 8_000));
    go(&phone, cloud);
    for n in 0..MAX_COPIES as u32 {
        let at = 5_000 + u64::from(n) * 1_000;
        let text = save_at(10 + n, at);
        put(&phone, &copy_name(&text, at), &text);
    }
    phone
}

#[test]
fn an_older_save_here_that_loses_is_kept() {
    let cloud = MemoryBackend::new();
    let phone = phone_with_copies(&cloud);
    // The phone's clock is behind.
    let behind = save_at(20, 2_000);
    put(&phone, "quick", &behind);
    let laptop = store();
    go(&laptop, &cloud);
    put(&laptop, "quick", &save_at(30, 9_000));
    go(&laptop, &cloud);

    let report = go(&phone, &cloud);
    assert_eq!(report.downloaded, ["quick"], "{report:?}");
    assert_eq!(
        phone.read(&copy_name(&behind, 2_000)).unwrap(),
        Some(behind),
        "the save here was replaced and no copy is left"
    );
    let copies = Saves::<Hiker, _>::new(phone).conflicts().unwrap();
    assert_eq!(copies.len(), MAX_COPIES);
}

#[test]
fn an_older_save_from_the_cloud_that_loses_is_kept() {
    let cloud = MemoryBackend::new();
    let phone = phone_with_copies(&cloud);
    let laptop = store();
    go(&laptop, &cloud);
    // The laptop's clock is behind.
    let behind = save_at(40, 2_000);
    put(&laptop, "quick", &behind);
    go(&laptop, &cloud);
    put(&phone, "quick", &save_at(50, 9_000));

    let report = go(&phone, &cloud);
    assert_eq!(report.uploaded, ["quick"], "{report:?}");
    assert_eq!(
        phone.read(&copy_name(&behind, 2_000)).unwrap(),
        Some(behind),
        "the cloud's save was replaced and no copy is left"
    );
}
