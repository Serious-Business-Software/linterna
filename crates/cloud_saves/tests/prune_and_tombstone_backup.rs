//! Conflict copies on conditional backends are pruned to [`MAX_COPIES`] (whether local or remote wins), and a
//! remote tombstone that deletes a local save keeps a restorable backup copy subject to the same cap without
//! creating spurious copies for slots already absent locally.

mod support;

use cloud_saves::{CloudBackend, MAX_COPIES, MemoryBackend, SyncReport, sync};
use game::save::{MemoryStore, SaveStore, Saves, SharedStore, conflict_name, sealed_hash};
use support::{Hiker, save_at};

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

    fn sync(&mut self, now_ms: u64) -> SyncReport {
        sync("hiker", &self.store, &mut self.cloud, now_ms)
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

    fn saves(&self) -> Saves<Hiker, SharedStore<MemoryStore>> {
        Saves::new(self.store.clone())
    }
}

fn copy_of(slot: &str, text: &str, saved_at_ms: u64) -> String {
    conflict_name(slot, saved_at_ms, sealed_hash(text).unwrap())
}

#[test]
fn conditional_backend_prunes_conflict_copies_when_remote_wins() {
    let cloud = MemoryBackend::new();
    assert!(cloud.capabilities().conditional_writes);
    let (mut phone, mut laptop) = (Device::new(&cloud), Device::new(&cloud));
    phone.put("quick", &save_at(1, 1));
    phone.sync(10);
    laptop.sync(10);

    for n in 0..5u32 {
        let base = u64::from(n) * 100;
        let mine = save_at(100 + n, 1_000 + base);
        let theirs = save_at(200 + n, 1_050 + base);
        phone.put("quick", &mine);
        laptop.put("quick", &theirs);
        laptop.sync(2_000 + base);

        let report = phone.sync(2_000 + base);
        assert_eq!(report.conflicts, ["quick"], "{report:?}");
        assert_eq!(report.downloaded, ["quick"], "{report:?}");
        assert_eq!(phone.get("quick"), Some(theirs));
        assert_eq!(
            phone.get(&copy_of("quick", &mine, 1_000 + base)),
            Some(mine)
        );
    }

    let copies = phone.saves().conflicts().unwrap();
    assert_eq!(copies.len(), MAX_COPIES);
    let ticks: Vec<u32> = copies
        .iter()
        .map(|c| c.info.as_ref().unwrap().tick)
        .collect();
    assert_eq!(ticks, [102, 103, 104]);
}

#[test]
fn conditional_backend_prunes_conflict_copies_when_local_wins() {
    let cloud = MemoryBackend::new();
    assert!(cloud.capabilities().conditional_writes);
    let (mut phone, mut laptop) = (Device::new(&cloud), Device::new(&cloud));
    phone.put("quick", &save_at(1, 1));
    phone.put("auto", &save_at(2, 2));
    phone.sync(10);
    laptop.sync(10);

    // Create one conflict copy on another slot ("auto") to confirm pruning is scoped per slot.
    let auto_old = save_at(50, 500);
    let auto_new = save_at(60, 600);
    laptop.put("auto", &auto_old);
    laptop.sync(610);
    phone.put("auto", &auto_new);
    assert_eq!(phone.sync(620).conflicts, ["auto"]);
    assert_eq!(laptop.sync(630).downloaded, ["auto"]);

    for n in 0..5u32 {
        let base = u64::from(n) * 100;
        let remote_old = save_at(100 + n, 1_000 + base);
        let local_new = save_at(200 + n, 1_050 + base);
        laptop.put("quick", &remote_old);
        laptop.sync(2_000 + base);
        phone.put("quick", &local_new);

        let report = phone.sync(2_000 + base);
        assert_eq!(report.conflicts, ["quick"], "{report:?}");
        assert_eq!(report.uploaded, ["quick"], "{report:?}");
        assert_eq!(phone.get("quick"), Some(local_new));
        assert_eq!(
            phone.get(&copy_of("quick", &remote_old, 1_000 + base)),
            Some(remote_old)
        );
        assert_eq!(laptop.sync(2_050 + base).downloaded, ["quick"]);
    }

    let copies = phone.saves().conflicts().unwrap();
    let quick_ticks: Vec<u32> = copies
        .iter()
        .filter(|c| c.slot == "quick")
        .map(|c| c.info.as_ref().unwrap().tick)
        .collect();
    let auto_ticks: Vec<u32> = copies
        .iter()
        .filter(|c| c.slot == "auto")
        .map(|c| c.info.as_ref().unwrap().tick)
        .collect();
    assert_eq!(quick_ticks.len(), MAX_COPIES);
    assert_eq!(quick_ticks, [102, 103, 104]);
    assert_eq!(auto_ticks, [50]);
}

#[test]
fn remote_tombstone_keeps_restorable_backup_copy_on_conditional_backend() {
    let cloud = MemoryBackend::new();
    assert!(cloud.capabilities().conditional_writes);
    let (mut phone, mut laptop) = (Device::new(&cloud), Device::new(&cloud));
    let original = save_at(42, 1_500);
    phone.put("quick", &original);
    assert_eq!(phone.sync(1_600).uploaded, ["quick"]);
    assert_eq!(laptop.sync(1_600).downloaded, ["quick"]);

    phone.delete("quick");
    assert_eq!(phone.sync(1_700).deleted_there, ["quick"]);

    let report = laptop.sync(1_800);
    assert_eq!(report.deleted_here, ["quick"], "{report:?}");
    assert!(report.conflicts.is_empty(), "{report:?}");
    assert_eq!(laptop.get("quick"), None);

    let copies = laptop.saves().conflicts().unwrap();
    assert_eq!(copies.len(), 1);
    assert_eq!(copies[0].slot, "quick");
    assert_eq!(copies[0].name, copy_of("quick", &original, 1_500));
    assert_eq!(copies[0].info.as_ref().unwrap().tick, 42);
    assert_eq!(laptop.get(&copies[0].name), Some(original.clone()));

    let mut saves = laptop.saves();
    let restored = saves.restore_conflict(&copies[0].name).unwrap();
    assert_eq!(restored.tick, 42);
    assert_eq!(laptop.get("quick"), Some(original.clone()));
    assert!(saves.conflicts().unwrap().is_empty());

    assert_eq!(laptop.sync(1_900).uploaded, ["quick"]);
    assert_eq!(phone.sync(2_000).downloaded, ["quick"]);
    assert_eq!(phone.get("quick"), Some(original));
}

#[test]
fn repeated_remote_tombstones_respect_max_copies() {
    let cloud = MemoryBackend::new();
    assert!(cloud.capabilities().conditional_writes);
    let (mut phone, mut laptop) = (Device::new(&cloud), Device::new(&cloud));

    for n in 0..5u32 {
        let base = u64::from(n) * 100;
        let save = save_at(200 + n, 1_000 + base);
        phone.put("quick", &save);
        assert_eq!(phone.sync(1_010 + base).uploaded, ["quick"]);
        assert_eq!(laptop.sync(1_020 + base).downloaded, ["quick"]);

        phone.delete("quick");
        assert_eq!(phone.sync(1_030 + base).deleted_there, ["quick"]);
        let report = laptop.sync(1_040 + base);
        assert_eq!(report.deleted_here, ["quick"], "{report:?}");
        assert_eq!(laptop.get("quick"), None);
    }

    let copies = laptop.saves().conflicts().unwrap();
    assert_eq!(copies.len(), MAX_COPIES);
    let ticks: Vec<u32> = copies
        .iter()
        .map(|c| c.info.as_ref().unwrap().tick)
        .collect();
    assert_eq!(ticks, [202, 203, 204]);
}

#[test]
fn remote_tombstone_for_already_absent_local_slot_creates_no_backup() {
    let cloud = MemoryBackend::new();
    assert!(cloud.capabilities().conditional_writes);
    let (mut phone, mut laptop) = (Device::new(&cloud), Device::new(&cloud));

    // A fresh device that never had the slot sees the tombstone without making a copy.
    phone.put("quick", &save_at(10, 1_000));
    phone.sync(1_010);
    phone.delete("quick");
    assert_eq!(phone.sync(1_020).deleted_there, ["quick"]);

    let report = laptop.sync(1_030);
    assert!(report.deleted_here.is_empty(), "{report:?}");
    assert_eq!(laptop.get("quick"), None);
    assert!(laptop.saves().conflicts().unwrap().is_empty());

    // A device that already deleted the same slot locally also creates no spurious backup.
    phone.put("auto", &save_at(20, 2_000));
    phone.sync(2_010);
    laptop.sync(2_020);
    phone.delete("auto");
    laptop.delete("auto");
    assert_eq!(phone.sync(2_030).deleted_there, ["auto"]);

    let report = laptop.sync(2_040);
    assert!(report.deleted_here.is_empty(), "{report:?}");
    assert_eq!(laptop.get("auto"), None);
    assert!(laptop.saves().conflicts().unwrap().is_empty());
}

#[test]
fn prune_evicts_copy_matching_winning_save_first() {
    // Remote-wins path (pull): a newer conflict copy matching the winning remote save is dropped
    // before older non-matching copies.
    let cloud = MemoryBackend::new();
    let (mut phone, mut laptop) = (Device::new(&cloud), Device::new(&cloud));
    phone.put("quick", &save_at(1, 1));
    phone.sync(10);
    laptop.sync(10);

    let old_a = save_at(10, 100);
    let old_b = save_at(20, 200);
    let loser = save_at(30, 300);
    let winner = save_at(50, 500);
    let winner_copy = copy_of("quick", &winner, 500);
    phone.put(&copy_of("quick", &old_a, 100), &old_a);
    phone.put(&copy_of("quick", &old_b, 200), &old_b);
    phone.put(&winner_copy, &winner);

    phone.put("quick", &loser);
    laptop.put("quick", &winner);
    laptop.sync(600);

    let report = phone.sync(610);
    assert_eq!(report.conflicts, ["quick"], "{report:?}");
    assert_eq!(report.downloaded, ["quick"], "{report:?}");
    assert_eq!(phone.get("quick"), Some(winner));
    assert_eq!(phone.get(&winner_copy), None);
    let ticks: Vec<u32> = phone
        .saves()
        .conflicts()
        .unwrap()
        .iter()
        .map(|c| c.info.as_ref().unwrap().tick)
        .collect();
    assert_eq!(ticks.len(), MAX_COPIES);
    assert_eq!(ticks, [10, 20, 30]);

    // Local-wins path (resolve): a newer conflict copy matching the winning local save is dropped
    // before older non-matching copies.
    let cloud = MemoryBackend::new();
    let (mut phone, mut laptop) = (Device::new(&cloud), Device::new(&cloud));
    phone.put("quick", &save_at(1, 1));
    phone.sync(10);
    laptop.sync(10);

    let old_a = save_at(11, 100);
    let old_b = save_at(21, 200);
    let remote_loser = save_at(31, 300);
    let local_winner = save_at(60, 600);
    let winner_copy = copy_of("quick", &local_winner, 600);
    phone.put(&copy_of("quick", &old_a, 100), &old_a);
    phone.put(&copy_of("quick", &old_b, 200), &old_b);
    phone.put(&winner_copy, &local_winner);

    laptop.put("quick", &remote_loser);
    laptop.sync(610);
    phone.put("quick", &local_winner);

    let report = phone.sync(620);
    assert_eq!(report.conflicts, ["quick"], "{report:?}");
    assert_eq!(report.uploaded, ["quick"], "{report:?}");
    assert_eq!(phone.get("quick"), Some(local_winner));
    assert_eq!(phone.get(&winner_copy), None);
    let ticks: Vec<u32> = phone
        .saves()
        .conflicts()
        .unwrap()
        .iter()
        .map(|c| c.info.as_ref().unwrap().tick)
        .collect();
    assert_eq!(ticks.len(), MAX_COPIES);
    assert_eq!(ticks, [11, 21, 31]);
}

#[test]
fn equal_timestamp_conflict_copies_prune_deterministically_by_name() {
    let saves: Vec<String> = (0..5u32).map(|n| save_at(10 + n, 5_000)).collect();

    for reverse in [false, true] {
        let cloud = MemoryBackend::new();
        let (mut phone, mut laptop) = (Device::new(&cloud), Device::new(&cloud));
        phone.put("quick", &save_at(1, 1));
        phone.sync(10);
        laptop.sync(10);

        let order: Vec<usize> = if reverse {
            (0..saves.len()).rev().collect()
        } else {
            (0..saves.len()).collect()
        };
        // The copy just made always stays, and of the others the first by name goes.
        let mut expected: Vec<String> = Vec::new();
        for (step, idx) in order.into_iter().enumerate() {
            expected.sort();
            if expected.len() == MAX_COPIES {
                expected.remove(0);
            }
            expected.push(copy_of("quick", &saves[idx], 5_000));
            let step_u32 = u32::try_from(step).unwrap();
            let winner = save_at(100 + step_u32, 9_000 + u64::from(step_u32));
            phone.put("quick", &saves[idx]);
            laptop.put("quick", &winner);
            laptop.sync(10_000 + u64::from(step_u32));
            let report = phone.sync(10_000 + u64::from(step_u32));
            assert_eq!(report.conflicts, ["quick"], "{report:?}");
            assert_eq!(report.downloaded, ["quick"], "{report:?}");
        }

        let mut kept: Vec<String> = phone
            .saves()
            .conflicts()
            .unwrap()
            .into_iter()
            .map(|c| c.name)
            .collect();
        kept.sort();
        expected.sort();
        assert_eq!(kept, expected);
    }
}

#[test]
fn prefix_overlapping_hyphenated_slots_prune_independently() {
    let cloud = MemoryBackend::new();
    let (mut phone, mut laptop) = (Device::new(&cloud), Device::new(&cloud));
    phone.put("quick", &save_at(1, 1));
    phone.put("quick-2", &save_at(2, 2));
    phone.sync(10);
    laptop.sync(10);

    // Seed two conflict copies on "quick-2".
    for n in 0..2u32 {
        let base = u64::from(n) * 100;
        let mine = save_at(10 + n, 100 + base);
        let theirs = save_at(50 + n, 150 + base);
        phone.put("quick-2", &mine);
        laptop.put("quick-2", &theirs);
        laptop.sync(500 + base);
        assert_eq!(phone.sync(510 + base).conflicts, ["quick-2"]);
    }

    // Trigger 5 conflicts on "quick"; pruning "quick" must leave "quick-2" untouched.
    for n in 0..5u32 {
        let base = u64::from(n) * 100;
        let mine = save_at(100 + n, 1_000 + base);
        let theirs = save_at(150 + n, 1_050 + base);
        phone.put("quick", &mine);
        laptop.put("quick", &theirs);
        laptop.sync(2_000 + base);
        assert_eq!(phone.sync(2_010 + base).conflicts, ["quick"]);
    }

    let copies = phone.saves().conflicts().unwrap();
    let quick_ticks: Vec<u32> = copies
        .iter()
        .filter(|c| c.slot == "quick")
        .map(|c| c.info.as_ref().unwrap().tick)
        .collect();
    let quick_2_ticks: Vec<u32> = copies
        .iter()
        .filter(|c| c.slot == "quick-2")
        .map(|c| c.info.as_ref().unwrap().tick)
        .collect();
    assert_eq!(quick_ticks, [102, 103, 104]);
    assert_eq!(quick_2_ticks, [10, 11]);

    // Trigger 4 more conflicts on "quick-2"; pruning "quick-2" must leave "quick" untouched.
    for n in 0..4u32 {
        let base = u64::from(n) * 100;
        let mine = save_at(200 + n, 3_000 + base);
        let theirs = save_at(250 + n, 3_050 + base);
        phone.put("quick-2", &mine);
        laptop.put("quick-2", &theirs);
        laptop.sync(4_000 + base);
        assert_eq!(phone.sync(4_010 + base).conflicts, ["quick-2"]);
    }

    let copies = phone.saves().conflicts().unwrap();
    let quick_ticks: Vec<u32> = copies
        .iter()
        .filter(|c| c.slot == "quick")
        .map(|c| c.info.as_ref().unwrap().tick)
        .collect();
    let quick_2_ticks: Vec<u32> = copies
        .iter()
        .filter(|c| c.slot == "quick-2")
        .map(|c| c.info.as_ref().unwrap().tick)
        .collect();
    assert_eq!(quick_ticks, [102, 103, 104]);
    assert_eq!(quick_2_ticks, [201, 202, 203]);
}

#[test]
fn damaged_local_save_is_not_deleted_or_backed_up_by_remote_tombstone() {
    let cloud = MemoryBackend::new();
    let (mut phone, mut laptop) = (Device::new(&cloud), Device::new(&cloud));
    phone.put("quick", &save_at(10, 1_000));
    phone.sync(1_010);
    laptop.sync(1_020);

    phone.delete("quick");
    assert_eq!(phone.sync(1_030).deleted_there, ["quick"]);

    let damaged = "{\"format\":\"linterna-save\",\"corrupt\":true}";
    laptop.put("quick", damaged);

    let report = laptop.sync(1_040);
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(report.failed[0].0, "quick");
    assert!(report.deleted_here.is_empty(), "{report:?}");
    assert_eq!(laptop.get("quick").as_deref(), Some(damaged));
    assert!(laptop.saves().conflicts().unwrap().is_empty());
}
