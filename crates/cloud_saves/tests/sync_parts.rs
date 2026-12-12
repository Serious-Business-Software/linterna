//! The parts sync is built from: tombstones, the checks on what is uploaded and downloaded, the sync record in its
//! reserved slot, and the shared store's sync lock.

mod support;

use cloud_saves::{
    Content, RECORD_SLOT, RemoteSlot, SyncRecord, Synced, TOMBSTONE_FORMAT, Version, save_meta,
    tombstone, verify,
};
use game::save::{MemoryStore, SaveStore, Saves, SharedStore, sealed_hash};
use support::{Hiker, save_at};

fn remote(meta: cloud_saves::SlotMeta) -> RemoteSlot {
    RemoteSlot {
        slot: "quick".into(),
        version: Version("v1".into()),
        meta,
    }
}

#[test]
fn a_local_save_is_described_by_its_own_checksum() {
    let text = save_at(30, 1234);
    let meta = save_meta("hiker", &text).unwrap();
    assert_eq!(meta.content_hash, sealed_hash(&text).unwrap());
    assert_eq!(
        (meta.saved_at_ms, meta.tick, meta.size),
        (1234, 30, text.len() as u64)
    );
    assert!(!meta.tombstone);
    assert_ne!(
        save_meta("hiker", &save_at(31, 1234)).unwrap().content_hash,
        meta.content_hash
    );

    assert!(save_meta("other", &text).unwrap_err().contains("hiker"));
    let damaged = text.replacen("\"tick\":30", "\"tick\":31", 1);
    assert!(save_meta("hiker", &damaged).is_err());
    assert!(save_meta("hiker", "{}").is_err());
}

#[test]
fn a_download_must_be_what_the_cloud_recorded() {
    let text = save_at(30, 1);
    let meta = save_meta("hiker", &text).unwrap();
    let hash = meta.content_hash.clone();
    assert_eq!(
        verify("hiker", &remote(meta.clone()), text.as_bytes()),
        Ok(Content::Save(hash))
    );

    let other = save_at(40, 1);
    assert!(verify("hiker", &remote(meta.clone()), other.as_bytes()).is_err());
    assert!(verify("other", &remote(meta.clone()), text.as_bytes()).is_err());
    let damaged = text.replacen("\"seed\":9", "\"seed\":8", 1);
    assert!(verify("hiker", &remote(meta.clone()), damaged.as_bytes()).is_err());
    assert!(verify("hiker", &remote(meta), &[0xff, 0xfe]).is_err());
}

#[test]
fn tombstones_are_sealed_and_checked() {
    let (text, meta) = tombstone("hiker", "quick", 5000);
    assert!(text.contains(TOMBSTONE_FORMAT));
    assert!(meta.tombstone);
    assert_eq!(
        (meta.saved_at_ms, meta.tick, meta.size),
        (5000, 0, text.len() as u64)
    );
    assert_eq!(
        verify("hiker", &remote(meta.clone()), text.as_bytes()),
        Ok(Content::Deleted)
    );
    assert_ne!(
        tombstone("hiker", "quick", 5001).1.content_hash,
        meta.content_hash
    );

    assert!(verify("other", &remote(meta.clone()), text.as_bytes()).is_err());
    let damaged = text.replacen("5000", "5009", 1);
    assert!(verify("hiker", &remote(meta.clone()), damaged.as_bytes()).is_err());
    let save = save_at(3, 1);
    assert!(verify("hiker", &remote(meta), save.as_bytes()).is_err());
    let mut as_save = save_meta("hiker", &save).unwrap();
    as_save.content_hash = sealed_hash(&text).unwrap().into();
    assert!(verify("hiker", &remote(as_save), text.as_bytes()).is_err());
}

#[test]
fn the_record_lives_in_its_reserved_slot_per_backend() {
    let mut store = MemoryStore::default();
    assert_eq!(SyncRecord::load(&store).unwrap(), SyncRecord::default());
    let mut record = SyncRecord::default();
    let synced = Synced {
        version: Some(Version("v7".into())),
        hash: Some("00112233aabbccdd".into()),
    };
    record.set("memory:1", "quick", synced.clone());
    record.set(
        "memory:1",
        "auto",
        Synced {
            version: None,
            hash: None,
        },
    );
    record.save(&mut store).unwrap();
    assert!(store.docs.contains_key(RECORD_SLOT));

    let back = SyncRecord::load(&store).unwrap();
    assert_eq!(back.get("memory:1", "quick"), Some(&synced));
    assert_eq!(back.get("memory:2", "quick"), None);
    assert_eq!(back.slots("memory:1"), ["auto", "quick"]);
    assert!(back.slots("memory:2").is_empty());

    store.write("quick", &save_at(5, 1)).unwrap();
    let saves = Saves::<Hiker, _>::new(store.clone());
    let listed: Vec<String> = saves.list().unwrap().into_iter().map(|(s, _)| s).collect();
    assert_eq!(listed, ["quick"]);

    store.write(RECORD_SLOT, "not json").unwrap();
    assert_eq!(SyncRecord::load(&store).unwrap(), SyncRecord::default());
}

#[test]
fn one_sync_at_a_time() {
    let shared = SharedStore::new(MemoryStore::default());
    let other = shared.clone();
    let held = shared.try_sync_lock().unwrap();
    assert!(other.try_sync_lock().is_none());
    drop(held);
    assert!(other.try_sync_lock().is_some());
    let mut writer = shared.clone();
    writer.write("quick", "text").unwrap();
    assert_eq!(other.read("quick").unwrap().as_deref(), Some("text"));
}
