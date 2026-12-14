//! Rollback netcode rule 13 to 15 roster construction, presence history and validated deserialization.

use netplay::{NetError, PeerId, Roster};
use serde_json::{Value, json};

#[test]
fn roster_tracks_presence_across_drop_and_rejoin() {
    let host = PeerId(1);
    let peer_b = PeerId(2);
    let spec = PeerId(3);

    // Empty roster, >4 slots, host without slot, reserved PeerIds and duplicate PeerIds are refused.
    assert_eq!(Roster::start(host, &[]), Err(NetError::EmptyRoster));
    assert_eq!(
        Roster::start(host, &[(host, 0)]),
        Err(NetError::EmptyRoster)
    );
    assert_eq!(
        Roster::start(host, &[(host, 2), (peer_b, 3)]),
        Err(NetError::TooManySlots { requested: 5 })
    );
    assert_eq!(
        Roster::start(host, &[(peer_b, 2)]),
        Err(NetError::HostHasNoSlot { host })
    );
    assert_eq!(
        Roster::start(host, &[(host, 0), (peer_b, 1)]),
        Err(NetError::HostHasNoSlot { host })
    );
    for reserved in [PeerId(0xFFFD), PeerId(0xFFFE), PeerId(0xFFFF)] {
        assert!(reserved.is_reserved());
        assert_eq!(
            Roster::start(reserved, &[(reserved, 1)]),
            Err(NetError::ReservedPeerId { peer: reserved })
        );
        assert_eq!(
            Roster::start(host, &[(host, 1), (reserved, 1)]),
            Err(NetError::ReservedPeerId { peer: reserved })
        );
        assert_eq!(
            Roster::start(host, &[(host, 1), (reserved, 0)]),
            Err(NetError::ReservedPeerId { peer: reserved })
        );
    }
    assert!(!host.is_reserved());
    assert_eq!(
        Roster::start(host, &[(host, 1), (peer_b, 1), (host, 1)]),
        Err(NetError::DuplicatePeer { peer: host })
    );
    assert_eq!(
        Roster::start(host, &[(host, 1), (host, 0)]),
        Err(NetError::DuplicatePeer { peer: host })
    );

    // Spectator (0 slots) is allowed and host may own a non-zero slot.
    let handed_over = Roster::start(host, &[(peer_b, 1), (spec, 0), (host, 2)]).unwrap();
    assert_eq!(
        handed_over.slots,
        [Some(peer_b), Some(host), Some(host), None]
    );
    assert_eq!(handed_over.owned_mask(spec), 0);
    assert_eq!(handed_over.owned_mask(host), 0b0110);
    assert_eq!(handed_over.present_at(0), 0b0111);
    assert_eq!(handed_over.validate(), Ok(()));

    let mut roster = Roster::start(host, &[(host, 1), (peer_b, 2)]).unwrap();
    assert_eq!(roster.host, host);
    assert_eq!(roster.epoch, 0);
    assert_eq!(roster.slots, [Some(host), Some(peer_b), Some(peer_b), None]);
    assert_eq!(roster.owned_mask(host), 0b0001);
    assert_eq!(roster.owned_mask(peer_b), 0b0110);
    assert_eq!(roster.present_at(0), 0b0111);
    assert_eq!(roster.present_at(50), 0b0111);

    // Slot 1 drops at tick 100 and rejoins at tick 250; slot 3 late-joins at tick 300.
    roster.set_present(1, 100, false).unwrap();
    roster.set_present(1, 250, true).unwrap();
    // An unowned slot cannot be marked present; the late joiner takes slot 3 first.
    assert_eq!(
        roster.set_present(3, 300, true),
        Err(NetError::UnownedPresent { slot: 3 })
    );
    roster.slots[3] = Some(PeerId(4));
    roster.set_present(3, 300, true).unwrap();

    assert_eq!(roster.present_at(0), 0b0111);
    assert_eq!(roster.present_at(99), 0b0111);
    assert_eq!(roster.present_at(100), 0b0101);
    assert_eq!(roster.present_at(249), 0b0101);
    assert_eq!(roster.present_at(250), 0b0111);
    assert_eq!(roster.present_at(299), 0b0111);
    assert_eq!(roster.present_at(300), 0b1111);

    // Rule 14: a later-epoch change at the same tick replaces the earlier one (joiner dropped at join tick).
    roster.set_present(3, 300, false).unwrap();
    assert_eq!(roster.present_at(300), 0b0111);
    assert_eq!(roster.changes[3], vec![(300, false)]);
    assert_eq!(roster.validate(), Ok(()));

    // A roster whose unowned slot is left present fails validation.
    let mut stray = roster.clone();
    stray.slots[3] = None;
    stray.changes[3] = vec![(300, true)];
    assert_eq!(stray.validate(), Err(NetError::UnownedPresent { slot: 3 }));

    // Out-of-order change and invalid slot are refused.
    assert_eq!(
        roster.set_present(1, 200, false),
        Err(NetError::OutOfOrderChange {
            slot: 1,
            tick: 200,
            latest: 250,
        })
    );
    assert_eq!(
        roster.set_present(4, 300, true),
        Err(NetError::InvalidSlot { slot: 4 })
    );
}

#[test]
fn roster_deserialization_validates_invariants() {
    let host = PeerId(1);
    let peer_b = PeerId(2);
    let mut roster = Roster::start(host, &[(host, 1), (peer_b, 1)]).unwrap();
    roster.set_present(1, 50, false).unwrap();
    roster.set_present(1, 120, true).unwrap();

    // Valid roster round-trips cleanly.
    let json_text = serde_json::to_string(&roster).unwrap();
    let reparsed: Roster = serde_json::from_str(&json_text).unwrap();
    assert_eq!(reparsed, roster);

    // Unknown field is rejected.
    let mut extra: Value = serde_json::from_str(&json_text).unwrap();
    extra
        .as_object_mut()
        .unwrap()
        .insert("extra".into(), Value::Bool(true));
    assert!(serde_json::from_value::<Roster>(extra).is_err());

    // Unsorted changes are rejected by both deserialize and validate.
    let unsorted = json!({
        "slots": [1, 2, null, null],
        "changes": [[[0, true]], [[10, true], [5, false]], [], []],
        "epoch": 1,
        "host": 1
    });
    assert!(serde_json::from_value::<Roster>(unsorted).is_err());

    // Duplicate tick in changes is rejected by both deserialize and validate.
    let dup_tick = json!({
        "slots": [1, 2, null, null],
        "changes": [[[0, true]], [[10, true], [10, false]], [], []],
        "epoch": 1,
        "host": 1
    });
    assert!(serde_json::from_value::<Roster>(dup_tick).is_err());

    // Reserved host or slot owner PeerId is rejected.
    let reserved_host = json!({
        "slots": [65533, null, null, null],
        "changes": [[[0, true]], [], [], []],
        "epoch": 0,
        "host": 65533
    });
    assert!(serde_json::from_value::<Roster>(reserved_host).is_err());

    let reserved_slot = json!({
        "slots": [1, 65534, null, null],
        "changes": [[[0, true]], [[0, true]], [], []],
        "epoch": 0,
        "host": 1
    });
    assert!(serde_json::from_value::<Roster>(reserved_slot).is_err());

    // Empty slots and host-without-slot are rejected.
    let empty_slots = json!({
        "slots": [null, null, null, null],
        "changes": [[], [], [], []],
        "epoch": 0,
        "host": 1
    });
    assert!(serde_json::from_value::<Roster>(empty_slots).is_err());

    let no_host_slot = json!({
        "slots": [2, null, null, null],
        "changes": [[[0, true]], [], [], []],
        "epoch": 0,
        "host": 1
    });
    assert!(serde_json::from_value::<Roster>(no_host_slot).is_err());

    // Owned slot with empty presence history is rejected.
    let missing_presence = json!({
        "slots": [1, null, null, null],
        "changes": [[], [], [], []],
        "epoch": 0,
        "host": 1
    });
    assert!(serde_json::from_value::<Roster>(missing_presence).is_err());

    // Direct validate() catches mutated invariants with exact error variants.
    let mut bad_dup = roster.clone();
    bad_dup.changes[1].push((120, false));
    assert_eq!(
        bad_dup.validate(),
        Err(NetError::DuplicateChangeTick { slot: 1, tick: 120 })
    );

    let mut bad_order = roster.clone();
    bad_order.changes[1].push((100, false));
    assert_eq!(
        bad_order.validate(),
        Err(NetError::OutOfOrderChange {
            slot: 1,
            tick: 100,
            latest: 120,
        })
    );

    let mut bad_missing = roster.clone();
    bad_missing.changes[0].clear();
    assert_eq!(
        bad_missing.validate(),
        Err(NetError::MissingPresence { slot: 0 })
    );

    let mut bad_empty = roster.clone();
    bad_empty.slots = [None; 4];
    assert_eq!(bad_empty.validate(), Err(NetError::EmptyRoster));

    let mut bad_host = roster.clone();
    bad_host.slots = [Some(peer_b), None, None, None];
    assert_eq!(bad_host.validate(), Err(NetError::HostHasNoSlot { host }));

    let mut bad_reserved = roster;
    bad_reserved.slots[1] = Some(PeerId(0xFFFF));
    assert_eq!(
        bad_reserved.validate(),
        Err(NetError::ReservedPeerId {
            peer: PeerId(0xFFFF)
        })
    );
}
