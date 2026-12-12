//! The in-memory backend: two handles to one store act as two devices, every write is conditional, versions are
//! never reused, tombstones stand in for deletes, and limits and games are kept apart.

use cloud_saves::{CloudBackend, CloudError, Expect, MemoryBackend, SlotMeta, Version};

fn meta(hash: &str, tick: u32, size: usize) -> SlotMeta {
    SlotMeta {
        content_hash: hash.into(),
        saved_at_ms: 1_000 + u64::from(tick),
        tick,
        size: size as u64,
        tombstone: false,
    }
}

fn tombstone() -> SlotMeta {
    SlotMeta {
        content_hash: "dead".into(),
        saved_at_ms: 9_000,
        tick: 0,
        size: 4,
        tombstone: true,
    }
}

#[test]
fn two_handles_share_one_store_and_writes_are_conditional() {
    let mut phone = MemoryBackend::new();
    let mut laptop = phone.clone();
    assert_eq!(phone.id(), laptop.id());
    assert_ne!(phone.id(), MemoryBackend::new().id());
    assert!(phone.capabilities().conditional_writes);

    let first = phone
        .upload("g", "quick", b"one", &meta("a1", 10, 3), &Expect::Absent)
        .unwrap();
    let (seen, bytes) = laptop.download("g", "quick").unwrap().unwrap();
    assert_eq!((seen.clone(), bytes), (first.clone(), b"one".to_vec()));
    assert_eq!(laptop.list("g").unwrap(), vec![first.clone()]);

    let again = laptop.upload("g", "quick", b"two", &meta("b2", 20, 3), &Expect::Absent);
    assert_eq!(
        again,
        Err(CloudError::Conflict {
            current: Some(first.clone())
        })
    );
    let second = laptop
        .upload(
            "g",
            "quick",
            b"two",
            &meta("b2", 20, 3),
            &Expect::Version(first.version.clone()),
        )
        .unwrap();
    assert_ne!(second.version, first.version);
    let stale = phone.upload(
        "g",
        "quick",
        b"three",
        &meta("c3", 30, 5),
        &Expect::Version(first.version),
    );
    assert_eq!(
        stale,
        Err(CloudError::Conflict {
            current: Some(second.clone())
        })
    );
    assert_eq!(phone.download("g", "quick").unwrap().unwrap().1, b"two");
    assert_eq!(phone.download("g", "other").unwrap(), None);
}

#[test]
fn deletes_are_tombstones_and_only_tombstones_are_removed() {
    let mut cloud = MemoryBackend::new();
    let save = cloud
        .upload("g", "s", b"save", &meta("a", 1, 4), &Expect::Absent)
        .unwrap();
    assert!(matches!(
        cloud.remove("g", "s", &save.version),
        Err(CloudError::Other(_))
    ));
    let dead = cloud
        .upload(
            "g",
            "s",
            b"dead",
            &tombstone(),
            &Expect::Version(save.version.clone()),
        )
        .unwrap();
    assert!(dead.meta.tombstone);
    assert!(matches!(
        cloud.remove("g", "s", &save.version),
        Err(CloudError::Conflict { current: Some(_) })
    ));
    cloud.remove("g", "s", &dead.version).unwrap();
    assert_eq!(cloud.list("g").unwrap(), vec![]);
    assert_eq!(
        cloud.remove("g", "s", &dead.version),
        Err(CloudError::Conflict { current: None })
    );
    let reborn = cloud
        .upload("g", "s", b"new", &meta("n", 2, 3), &Expect::Absent)
        .unwrap();
    assert!(![save.version, dead.version].contains(&reborn.version));
}

#[test]
fn limits_count_live_saves_and_games_are_apart() {
    let mut cloud = MemoryBackend::new().with_limits(Some(8), Some(2));
    assert_eq!(cloud.capabilities().max_slots, Some(2));
    assert_eq!(
        cloud.upload("g", "big", b"123456789", &meta("x", 1, 9), &Expect::Absent),
        Err(CloudError::TooLarge { max: 8 })
    );
    let a = cloud
        .upload("g", "a", b"a", &meta("a", 1, 1), &Expect::Absent)
        .unwrap();
    cloud
        .upload("g", "b", b"b", &meta("b", 1, 1), &Expect::Absent)
        .unwrap();
    assert_eq!(
        cloud.upload("g", "c", b"c", &meta("c", 1, 1), &Expect::Absent),
        Err(CloudError::SlotLimit)
    );
    cloud
        .upload(
            "g",
            "a",
            b"a2",
            &meta("a2", 2, 2),
            &Expect::Version(a.version.clone()),
        )
        .unwrap();
    let a2 = cloud.download("g", "a").unwrap().unwrap().0;
    cloud
        .upload(
            "g",
            "a",
            b"dead",
            &tombstone(),
            &Expect::Version(a2.version),
        )
        .unwrap();
    cloud
        .upload("g", "c", b"c", &meta("c", 1, 1), &Expect::Absent)
        .unwrap();
    cloud
        .upload("other", "a", b"o", &meta("o", 1, 1), &Expect::Absent)
        .unwrap();
    let mut names: Vec<String> = cloud
        .list("g")
        .unwrap()
        .into_iter()
        .map(|r| r.slot)
        .collect();
    names.sort();
    assert_eq!(names, ["a", "b", "c"]);
    assert_eq!(cloud.list("other").unwrap().len(), 1);
    assert_eq!(cloud.list("none").unwrap(), vec![]);
}

#[test]
fn without_conditional_writes_the_last_writer_wins() {
    let mut cloud = MemoryBackend::new().without_conditional_writes();
    assert!(!cloud.capabilities().conditional_writes);
    cloud
        .upload("g", "s", b"one", &meta("a", 1, 3), &Expect::Absent)
        .unwrap();
    let stale = Expect::Version(Version("never".into()));
    cloud
        .upload("g", "s", b"two", &meta("b", 2, 3), &Expect::Absent)
        .unwrap();
    cloud
        .upload("g", "s", b"three", &meta("c", 3, 5), &stale)
        .unwrap();
    assert_eq!(cloud.download("g", "s").unwrap().unwrap().1, b"three");
}
