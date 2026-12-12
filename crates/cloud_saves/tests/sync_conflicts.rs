//! Conflicts: the later save wins on both devices and the other is kept as a conflict copy that the game can list,
//! restore and delete; without conditional writes every replaced save is kept, the newest three per slot.

mod support;

use cloud_saves::{CloudBackend, MAX_COPIES, MemoryBackend, sync};
use game::save::{
    CONFLICT_PREFIX, MemoryStore, SaveError, SaveStore, Saves, SharedStore, conflict_name,
    parse_conflict_name, sealed_hash,
};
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

    fn sync(&mut self) -> cloud_saves::SyncReport {
        sync("hiker", &self.store, &mut self.cloud, 99)
    }

    fn put(&self, slot: &str, text: &str) {
        self.store.clone().write(slot, text).unwrap();
    }

    fn get(&self, slot: &str) -> Option<String> {
        self.store.read(slot).unwrap()
    }

    fn saves(&self) -> Saves<Hiker, SharedStore<MemoryStore>> {
        Saves::new(self.store.clone())
    }
}

fn copy_of(text: &str, saved_at_ms: u64) -> String {
    conflict_name("quick", saved_at_ms, sealed_hash(text).unwrap())
}

#[test]
fn the_later_save_wins_everywhere_and_the_other_is_kept() {
    let cloud = MemoryBackend::new();
    let (mut phone, mut laptop) = (Device::new(&cloud), Device::new(&cloud));
    phone.put("quick", &save_at(10, 100));
    phone.sync();
    laptop.sync();
    let (early, late) = (save_at(20, 200), save_at(30, 300));
    phone.put("quick", &late);
    laptop.put("quick", &early);
    phone.sync();

    let report = laptop.sync();
    assert_eq!(report.conflicts, ["quick"]);
    assert_eq!(laptop.get("quick").as_deref(), Some(late.as_str()));
    assert_eq!(
        laptop.get(&copy_of(&early, 200)).as_deref(),
        Some(early.as_str())
    );
    let copies = laptop.saves().conflicts().unwrap();
    assert_eq!(copies.len(), 1);
    assert_eq!(
        (
            copies[0].slot.as_str(),
            copies[0].info.as_ref().unwrap().tick
        ),
        ("quick", 20)
    );
    let listed: Vec<String> = laptop
        .saves()
        .list()
        .unwrap()
        .into_iter()
        .map(|(s, _)| s)
        .collect();
    assert_eq!(listed, ["quick"]);

    let mut fresh = Device::new(&cloud);
    let latest = save_at(40, 400);
    fresh.put("quick", &latest);
    assert_eq!(fresh.sync().conflicts, ["quick"]);
    assert_eq!(
        fresh.get(&copy_of(&late, 300)).as_deref(),
        Some(late.as_str())
    );
    assert_eq!(phone.sync().downloaded, ["quick"]);
    assert_eq!(phone.get("quick"), Some(latest));
    assert!(phone.saves().conflicts().unwrap().is_empty());

    let names: Vec<String> = cloud
        .clone()
        .list("hiker")
        .unwrap()
        .into_iter()
        .map(|r| r.slot)
        .collect();
    assert_eq!(names, ["quick"]);
}

#[test]
fn a_tie_is_settled_the_same_way_on_both_devices() {
    let cloud = MemoryBackend::new();
    let (mut phone, mut laptop) = (Device::new(&cloud), Device::new(&cloud));
    let (a, b) = (save_at(11, 500), save_at(12, 500));
    let winner = if sealed_hash(&a) > sealed_hash(&b) {
        &a
    } else {
        &b
    };
    phone.put("quick", &a);
    laptop.put("quick", &b);
    phone.sync();
    laptop.sync();
    phone.sync();
    assert_eq!(phone.get("quick").as_ref(), Some(winner));
    assert_eq!(laptop.get("quick").as_ref(), Some(winner));
}

#[test]
fn a_copy_can_be_restored_or_deleted() {
    let cloud = MemoryBackend::new();
    let (mut phone, mut laptop) = (Device::new(&cloud), Device::new(&cloud));
    let (early, late) = (save_at(20, 200), save_at(30, 300));
    phone.put("quick", &late);
    phone.sync();
    laptop.put("quick", &early);
    laptop.sync();

    let mut saves = laptop.saves();
    let name = copy_of(&early, 200);
    assert_eq!(saves.restore_conflict(&name).unwrap().tick, 20);
    assert_eq!(laptop.get("quick"), Some(early.clone()));
    assert!(saves.conflicts().unwrap().is_empty());
    assert_eq!(laptop.sync().uploaded, ["quick"]);
    assert_eq!(phone.sync().conflicts, Vec::<String>::new());
    assert_eq!(phone.get("quick"), Some(early));

    laptop.put(&name, &late);
    assert!(saves.delete_conflict(&name).unwrap());
    assert!(!saves.delete_conflict(&name).unwrap());
    assert_eq!(
        saves.restore_conflict(&name),
        Err(SaveError::NotFound(name.clone()))
    );
    assert_eq!(saves.restore_conflict("quick"), Err(SaveError::BadSlotName));
    assert_eq!(
        saves.delete_conflict("linterna-cloud"),
        Err(SaveError::BadSlotName)
    );
}

#[test]
fn conflict_names_carry_slot_time_and_hash() {
    let name = conflict_name("slot-1", 1234, "0123456789abcdef");
    assert_eq!(name, format!("{CONFLICT_PREFIX}slot-1-1234-01234567"));
    assert_eq!(
        parse_conflict_name(&name),
        Some(("slot-1".into(), 1234, "01234567".into()))
    );
    assert_eq!(parse_conflict_name("quick"), None);
    assert_eq!(parse_conflict_name("linterna-conflict-Bad-1-ab"), None);
    assert_eq!(parse_conflict_name("linterna-conflict-x-later-ab"), None);
}

#[test]
fn without_conditional_writes_replaced_saves_are_kept_newest_three() {
    let cloud = MemoryBackend::new().without_conditional_writes();
    let (mut phone, mut laptop) = (Device::new(&cloud), Device::new(&cloud));
    phone.put("quick", &save_at(1, 1));
    phone.sync();
    laptop.sync();
    for n in 0..5u32 {
        let mine = save_at(100 + n, 1000 + u64::from(n));
        let theirs = save_at(200 + n, 2000 + u64::from(n));
        phone.put("quick", &mine);
        phone.sync();
        laptop.put("quick", &theirs);
        laptop.sync();
        let report = phone.sync();
        assert_eq!(report.downloaded, ["quick"], "{report:?}");
        assert_eq!(phone.get("quick"), Some(theirs));
        assert_eq!(phone.get(&copy_of(&mine, 1000 + u64::from(n))), Some(mine));
    }
    let copies = phone.saves().conflicts().unwrap();
    assert_eq!(copies.len(), MAX_COPIES);
    let ticks: Vec<u32> = copies
        .iter()
        .map(|c| c.info.as_ref().unwrap().tick)
        .collect();
    assert_eq!(ticks, [102, 103, 104]);
}
