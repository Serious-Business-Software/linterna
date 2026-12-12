//! A running game syncs at the start, then after saves at most every 30 seconds, backs off while the cloud is
//! unavailable, and tells the player only about conflicts, damage, failures and a lost sign-in.

mod support;

use cloud_saves::{
    CloudError, MAX_BACKOFF_MS, MemoryBackend, PacedSync, Pacer, SYNC_GAP_MS, SyncReport,
    report_lines,
};
use game::save::{MemoryStore, SaveStore, SharedStore};
use support::save_at;

fn unavailable() -> SyncReport {
    SyncReport {
        stopped: Some(CloudError::Unavailable("offline".into())),
        ..SyncReport::default()
    }
}

#[test]
fn syncs_at_the_start_then_after_saves_at_most_every_gap() {
    let mut pacer = Pacer::default();
    assert!(pacer.due(0));
    pacer.ran(1_000, &SyncReport::default());
    assert!(!pacer.due(100_000), "nothing new to sync");
    pacer.saved();
    assert!(!pacer.due(1_000 + SYNC_GAP_MS - 1));
    assert!(pacer.due(1_000 + SYNC_GAP_MS));
}

#[test]
fn backs_off_while_the_cloud_is_unavailable() {
    let mut pacer = Pacer::default();
    let mut now = 0;
    let mut waits = Vec::new();
    for _ in 0..8 {
        pacer.ran(now, &unavailable());
        let next = (now..now + 2 * MAX_BACKOFF_MS)
            .step_by(1_000)
            .find(|&t| pacer.due(t))
            .unwrap();
        waits.push(next - now);
        now = next;
    }
    assert_eq!(waits[..5], [60_000, 120_000, 240_000, 480_000, 600_000]);
    assert!(waits.iter().all(|&w| w <= MAX_BACKOFF_MS));
    pacer.ran(now, &SyncReport::default());
    pacer.saved();
    assert!(pacer.due(now + SYNC_GAP_MS));
}

#[test]
fn the_player_hears_only_about_what_needs_them() {
    assert!(report_lines(&SyncReport::default()).is_empty());
    assert!(report_lines(&unavailable()).is_empty());
    let moved = SyncReport {
        uploaded: vec!["quick".into()],
        downloaded: vec!["auto".into()],
        ..SyncReport::default()
    };
    assert!(report_lines(&moved).is_empty());
    let trouble = SyncReport {
        conflicts: vec!["quick".into(), "auto".into()],
        damaged: vec![("slot-1".into(), "why".into())],
        failed: vec![("slot-2".into(), "why".into())],
        stopped: Some(CloudError::Unauthorized),
        ..SyncReport::default()
    };
    let lines: Vec<String> = report_lines(&trouble)
        .into_iter()
        .map(|[_, line]| line)
        .collect();
    assert_eq!(
        lines,
        [
            "Kept both versions of quick, auto",
            "The cloud copy of slot-1 is damaged; kept this one",
            "Could not sync slot-2",
            "Sign in to the cloud again",
        ]
    );
}

#[test]
fn a_paced_sync_moves_saves_between_running_games() {
    let cloud = MemoryBackend::new();
    let (phone, laptop) = (
        SharedStore::new(MemoryStore::default()),
        SharedStore::new(MemoryStore::default()),
    );
    let mut phone_sync = PacedSync::new("hiker", phone.clone(), Box::new(cloud.clone()));
    let mut laptop_sync = PacedSync::new("hiker", laptop.clone(), Box::new(cloud.clone()));
    assert!(phone_sync.poll(false, 0).is_empty());
    assert!(laptop_sync.poll(false, 0).is_empty());

    let text = save_at(25, 5);
    phone.clone().write("quick", &text).unwrap();
    phone_sync.poll(true, 10_000);
    laptop_sync.poll(false, 10_000);
    assert_eq!(
        laptop.read("quick").unwrap(),
        None,
        "the phone waits out the gap"
    );
    phone_sync.poll(false, SYNC_GAP_MS);
    laptop.clone().write("auto", &save_at(3, 1)).unwrap();
    laptop_sync.poll(true, SYNC_GAP_MS);
    assert_eq!(laptop.read("quick").unwrap(), Some(text));
}
