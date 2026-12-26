//! RN-14-1: DesyncReport construction, majority hash, and RecordDigest block hashing (rules 22, 24).

use fixed::StateHash;
use game::{Inputs, NetInputs, PlayerInput};
use netplay::PeerId;
use netplay::desync::{
    DesyncReport, build_desync_report, compare_record_digests, record_digest_blocks,
};
use std::collections::BTreeMap;

fn merged_tick(axis_x: i8) -> Inputs {
    let mut players = [PlayerInput::default(); 4];
    players[0] = PlayerInput {
        axis: [axis_x, 0],
        buttons: 1,
    };
    Inputs {
        players,
        mouse: None,
        aim: [None; 4],
        ui: None,
        net: Some(NetInputs {
            present: 0b0011,
            ui_player: 0,
            pointers: [None; 4],
        }),
        signal: None,
        motion: None,
        fingers: [None; 5],
        face: None,
        crank: None,
    }
}

#[test]
fn record_digest_blocks_cover_aligned_complete_blocks_and_compare_shared_range() {
    let inputs: Vec<Inputs> = (0..65)
        .map(|t| merged_tick(if t % 2 == 0 { 1 } else { -1 }))
        .collect();
    let hashes: Vec<StateHash> = (0..65).map(|t| StateHash { a: t, b: t * 3 }).collect();

    // Start 0, len 65 (ticks 0..=64), checksum_every = 30 -> complete blocks at 0 and 30 (60..64 incomplete).
    let full = record_digest_blocks(0, &inputs, &hashes, None, 30);
    assert_eq!(full.len(), 2);
    assert_eq!(full[0].0, 0);
    assert_eq!(full[1].0, 30);

    // Resumed member starting at tick 25 with ticks 25..=64 shares only block 30..60.
    let resumed = record_digest_blocks(25, &inputs[25..], &hashes[25..], None, 30);
    assert_eq!(resumed.len(), 1);
    assert_eq!(resumed[0].0, 30);
    assert_eq!(compare_record_digests(&full, &resumed), None);

    // Mutate hash at tick 45 -> block 30 differs; block 0 still agrees.
    let mut altered_hashes = hashes.clone();
    altered_hashes[45].a ^= 1;
    let altered = record_digest_blocks(0, &inputs, &altered_hashes, None, 30);
    assert_eq!(altered[0], full[0]);
    assert_ne!(altered[1], full[1]);
    assert_eq!(compare_record_digests(&full, &altered), Some(30));

    // No shared blocks compares nothing.
    let later = record_digest_blocks(60, &inputs[60..], &hashes[60..], None, 30);
    assert!(later.is_empty());
    assert_eq!(compare_record_digests(&full, &later), None);
}

#[test]
fn build_desync_report_finds_first_differing_tick_and_majority_hash() {
    let p1 = PeerId(1);
    let p2 = PeerId(2);
    let p3 = PeerId(3);
    let mut hashes = BTreeMap::new();
    let good = vec![
        StateHash { a: 10, b: 1 },
        StateHash { a: 11, b: 1 },
        StateHash { a: 12, b: 1 },
    ];
    let bad = vec![
        StateHash { a: 10, b: 1 },
        StateHash { a: 99, b: 1 }, // differs at tick 480 + 1 = 481
        StateHash { a: 100, b: 1 },
    ];
    hashes.insert(p1, good.clone());
    hashes.insert(p2, bad);
    hashes.insert(p3, good.clone());

    let report: DesyncReport =
        build_desync_report(p1, 480, 482, "checksum mismatch".into(), hashes, false);
    assert_eq!(report.first_differing_tick, Some(481));
    assert_eq!(report.majority_hash, Some(StateHash { a: 11, b: 1 }));
    assert!(!report.partial);

    // JSON round-trip (ready for desync.json in RN-19).
    let json = serde_json::to_string(&report).unwrap();
    let decoded: DesyncReport = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, report);
}
