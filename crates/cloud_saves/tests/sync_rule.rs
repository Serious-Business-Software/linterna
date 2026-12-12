//! Sync between two devices through one memory backend: changes travel both ways and then settle, deletes travel as
//! tombstones, a change beats a delete, two changes are reported as a conflict, a crash between a transfer and the
//! record heals, damaged cloud copies never replace a save, a slot missing from the cloud is not a delete, and an
//! unavailable cloud stops the run with nothing lost.

mod support;

use cloud_saves::{
    Capabilities, CloudBackend, CloudError, Expect, MemoryBackend, RECORD_SLOT, RemoteSlot,
    SlotMeta, SyncBusy, SyncReport, Version, save_meta, sync, try_sync,
};
use game::save::{MemoryStore, SaveStore, SharedStore};
use support::save_at;

struct Device {
    store: SharedStore<MemoryStore>,
    cloud: MemoryBackend,
}

impl Device {
    fn new(cloud: &MemoryBackend) -> Device {
        Device {
            store: SharedStore::new(MemoryStore::default()),
            cloud: cloud.clone(),
        }
    }

    fn sync(&mut self) -> SyncReport {
        sync("hiker", &self.store, &mut self.cloud, 99)
    }

    fn put(&self, slot: &str, text: &str) {
        self.store.clone().write(slot, text).unwrap();
    }

    fn get(&self, slot: &str) -> Option<String> {
        self.store.read(slot).unwrap()
    }

    fn delete(&self, slot: &str) {
        self.store.clone().remove(slot).unwrap();
    }
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn changes_travel_both_ways_and_settle() {
    let cloud = MemoryBackend::new();
    let (mut phone, mut laptop) = (Device::new(&cloud), Device::new(&cloud));
    let first = save_at(10, 1);
    phone.put("quick", &first);
    phone.put("auto", &save_at(20, 2));
    assert_eq!(phone.sync().uploaded, names(&["auto", "quick"]));
    assert_eq!(laptop.sync().downloaded, names(&["auto", "quick"]));
    assert_eq!(laptop.get("quick").as_deref(), Some(first.as_str()));
    assert_eq!(phone.sync(), SyncReport::default());
    assert_eq!(laptop.sync(), SyncReport::default());

    let later = save_at(30, 3);
    laptop.put("quick", &later);
    assert_eq!(laptop.sync().uploaded, names(&["quick"]));
    assert_eq!(phone.sync().downloaded, names(&["quick"]));
    assert_eq!(phone.get("quick"), Some(later));
    assert!(phone.get(RECORD_SLOT).is_some());
}

#[test]
fn deletes_travel_as_tombstones_and_a_change_beats_a_delete() {
    let cloud = MemoryBackend::new();
    let (mut phone, mut laptop) = (Device::new(&cloud), Device::new(&cloud));
    phone.put("quick", &save_at(10, 1));
    phone.put("auto", &save_at(11, 1));
    phone.sync();
    laptop.sync();

    phone.delete("quick");
    assert_eq!(phone.sync().deleted_there, names(&["quick"]));
    assert!(
        cloud
            .clone()
            .download("hiker", "quick")
            .unwrap()
            .unwrap()
            .0
            .meta
            .tombstone
    );
    assert_eq!(laptop.sync().deleted_here, names(&["quick"]));
    assert_eq!(laptop.get("quick"), None);
    assert_eq!(phone.sync(), SyncReport::default());

    phone.delete("auto");
    let changed = save_at(40, 5);
    laptop.put("auto", &changed);
    phone.sync();
    assert_eq!(laptop.sync().uploaded, names(&["auto"]));
    assert_eq!(phone.sync().downloaded, names(&["auto"]));
    assert_eq!(phone.get("auto"), Some(changed));

    let back = save_at(50, 6);
    laptop.put("quick", &back);
    assert_eq!(laptop.sync().uploaded, names(&["quick"]));
    assert_eq!(phone.sync().downloaded, names(&["quick"]));
}

#[test]
fn two_changes_are_a_conflict() {
    let cloud = MemoryBackend::new();
    let (mut phone, mut laptop) = (Device::new(&cloud), Device::new(&cloud));
    phone.put("quick", &save_at(10, 1));
    phone.sync();
    laptop.sync();
    let (mine, theirs) = (save_at(20, 2), save_at(30, 3));
    phone.put("quick", &mine);
    laptop.put("quick", &theirs);
    phone.sync();
    assert_eq!(laptop.sync().conflicts, names(&["quick"]));
    assert_eq!(laptop.get("quick"), Some(theirs));
    assert_eq!(phone.get("quick"), Some(mine));

    let mut fresh = Device::new(&cloud);
    fresh.put("quick", &save_at(70, 7));
    assert_eq!(fresh.sync().conflicts, names(&["quick"]));
}

#[test]
fn a_crash_before_the_record_is_written_heals() {
    let cloud = MemoryBackend::new();
    let (mut phone, mut laptop) = (Device::new(&cloud), Device::new(&cloud));
    phone.put("quick", &save_at(10, 1));
    phone.sync();
    laptop.sync();
    laptop.delete(RECORD_SLOT);
    phone.delete(RECORD_SLOT);
    assert_eq!(laptop.sync(), SyncReport::default());
    assert_eq!(phone.sync(), SyncReport::default());
    assert!(laptop.get(RECORD_SLOT).is_some());

    let newer = save_at(20, 2);
    phone.put("quick", &newer);
    assert_eq!(phone.sync().uploaded, names(&["quick"]));
    assert_eq!(laptop.sync().downloaded, names(&["quick"]));
    assert_eq!(laptop.get("quick"), Some(newer));
}

#[test]
fn a_damaged_cloud_copy_never_replaces_a_save() {
    let cloud = MemoryBackend::new();
    let (mut phone, mut laptop) = (Device::new(&cloud), Device::new(&cloud));
    let kept = save_at(10, 1);
    phone.put("quick", &kept);
    phone.sync();
    laptop.sync();
    let good = save_at(20, 2);
    let damaged = good.replacen("\"seed\":9", "\"seed\":8", 1);
    let current = cloud.clone().download("hiker", "quick").unwrap().unwrap().0;
    let meta = save_meta("hiker", &good).unwrap();
    let mut writer = cloud.clone();
    writer
        .upload(
            "hiker",
            "quick",
            damaged.as_bytes(),
            &meta,
            &Expect::Version(current.version),
        )
        .unwrap();
    let report = laptop.sync();
    assert_eq!(report.damaged.len(), 1, "{report:?}");
    assert_eq!(laptop.get("quick"), Some(kept));

    laptop.put("broken", "{\"format\":\"linterna-save\"}");
    let report = laptop.sync();
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert!(cloud.clone().download("hiker", "broken").unwrap().is_none());
}

/// The memory backend seen through a listing that has lost every slot.
struct Forgetful(MemoryBackend);

impl CloudBackend for Forgetful {
    fn id(&self) -> String {
        self.0.id()
    }
    fn capabilities(&self) -> Capabilities {
        self.0.capabilities()
    }
    fn list(&mut self, _game: &str) -> Result<Vec<RemoteSlot>, CloudError> {
        Ok(Vec::new())
    }
    fn download(
        &mut self,
        game: &str,
        slot: &str,
    ) -> Result<Option<(RemoteSlot, Vec<u8>)>, CloudError> {
        self.0.download(game, slot)
    }
    fn upload(
        &mut self,
        game: &str,
        slot: &str,
        bytes: &[u8],
        meta: &SlotMeta,
        expect: &Expect,
    ) -> Result<RemoteSlot, CloudError> {
        self.0.upload(game, slot, bytes, meta, expect)
    }
    fn remove(&mut self, game: &str, slot: &str, expect: &Version) -> Result<(), CloudError> {
        self.0.remove(game, slot, expect)
    }
}

#[test]
fn a_slot_missing_from_the_cloud_is_not_a_delete() {
    let cloud = MemoryBackend::new();
    let mut phone = Device::new(&cloud);
    let kept = save_at(10, 1);
    phone.put("quick", &kept);
    phone.sync();
    let report = sync("hiker", &phone.store, &mut Forgetful(cloud.clone()), 5);
    assert!(
        report.deleted_here.is_empty() && report.failed.is_empty(),
        "{report:?}"
    );
    assert_eq!(phone.get("quick"), Some(kept));
}

/// A backend whose uploads fail as unavailable.
struct Offline(MemoryBackend);

impl CloudBackend for Offline {
    fn id(&self) -> String {
        self.0.id()
    }
    fn capabilities(&self) -> Capabilities {
        self.0.capabilities()
    }
    fn list(&mut self, game: &str) -> Result<Vec<RemoteSlot>, CloudError> {
        self.0.list(game)
    }
    fn download(
        &mut self,
        game: &str,
        slot: &str,
    ) -> Result<Option<(RemoteSlot, Vec<u8>)>, CloudError> {
        self.0.download(game, slot)
    }
    fn upload(
        &mut self,
        _: &str,
        _: &str,
        _: &[u8],
        _: &SlotMeta,
        _: &Expect,
    ) -> Result<RemoteSlot, CloudError> {
        Err(CloudError::Unavailable("offline".into()))
    }
    fn remove(&mut self, _: &str, _: &str, _: &Version) -> Result<(), CloudError> {
        Err(CloudError::Unavailable("offline".into()))
    }
}

#[test]
fn an_unavailable_cloud_stops_the_run_and_loses_nothing() {
    let cloud = MemoryBackend::new();
    let mut phone = Device::new(&cloud);
    let (a, b) = (save_at(10, 1), save_at(20, 2));
    phone.put("a", &a);
    phone.put("b", &b);
    let report = sync("hiker", &phone.store, &mut Offline(cloud.clone()), 5);
    assert_eq!(
        report.stopped,
        Some(CloudError::Unavailable("offline".into()))
    );
    assert!(report.uploaded.is_empty());
    assert_eq!((phone.get("a"), phone.get("b")), (Some(a), Some(b)));
    assert_eq!(phone.sync().uploaded, names(&["a", "b"]));
}

#[test]
fn a_second_sync_waits_or_is_refused() {
    let cloud = MemoryBackend::new();
    let mut phone = Device::new(&cloud);
    let held = phone.store.try_sync_lock().unwrap();
    assert_eq!(
        try_sync("hiker", &phone.store, &mut phone.cloud, 1),
        Err(SyncBusy)
    );
    drop(held);
    assert!(try_sync("hiker", &phone.store, &mut phone.cloud, 1).is_ok());
}

/// Another device uploads its own save just before this device's first upload lands.
struct Racing {
    cloud: MemoryBackend,
    rival: Option<String>,
}

impl CloudBackend for Racing {
    fn id(&self) -> String {
        self.cloud.id()
    }
    fn capabilities(&self) -> Capabilities {
        self.cloud.capabilities()
    }
    fn list(&mut self, game: &str) -> Result<Vec<RemoteSlot>, CloudError> {
        self.cloud.list(game)
    }
    fn download(
        &mut self,
        game: &str,
        slot: &str,
    ) -> Result<Option<(RemoteSlot, Vec<u8>)>, CloudError> {
        self.cloud.download(game, slot)
    }
    fn upload(
        &mut self,
        game: &str,
        slot: &str,
        bytes: &[u8],
        meta: &SlotMeta,
        expect: &Expect,
    ) -> Result<RemoteSlot, CloudError> {
        if let Some(rival) = self.rival.take() {
            let rival_meta = save_meta(game, &rival).unwrap();
            self.cloud
                .upload(game, slot, rival.as_bytes(), &rival_meta, expect)
                .unwrap();
        }
        self.cloud.upload(game, slot, bytes, meta, expect)
    }
    fn remove(&mut self, game: &str, slot: &str, expect: &Version) -> Result<(), CloudError> {
        self.cloud.remove(game, slot, expect)
    }
}

#[test]
fn an_upload_that_loses_a_race_is_decided_again() {
    let cloud = MemoryBackend::new();
    let mut phone = Device::new(&cloud);
    phone.put("quick", &save_at(10, 1));
    phone.sync();
    let mine = save_at(20, 2);
    phone.put("quick", &mine);
    let rival = save_at(30, 3);
    let mut racing = Racing {
        cloud: cloud.clone(),
        rival: Some(rival.clone()),
    };
    let report = sync("hiker", &phone.store, &mut racing, 5);
    assert_eq!(report.conflicts, names(&["quick"]), "{report:?}");
    let held = cloud.clone().download("hiker", "quick").unwrap().unwrap().1;
    assert_eq!(held, rival.into_bytes());

    let fresh = Device::new(&cloud);
    let same = save_at(40, 4);
    fresh.put("auto", &same);
    let mut racing = Racing {
        cloud: cloud.clone(),
        rival: Some(same.clone()),
    };
    let report = sync("hiker", &fresh.store, &mut racing, 5);
    assert!(report.conflicts.iter().all(|s| s != "auto"), "{report:?}");
    assert!(report.failed.is_empty(), "{report:?}");
}
