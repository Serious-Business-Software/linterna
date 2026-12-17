//! RN-10b-1: all 28 control message tags and rule 36 sender-role table (rules 27a, 36).

use netplay::control::{AllowedSenders, CONTROL_ROLES, ControlError, ControlKind, SenderKind};

#[test]
fn all_28_control_kinds_and_rule_36_role_table() {
    assert_eq!(ControlKind::ALL.len(), 28);
    assert_eq!(CONTROL_ROLES.len(), 28);

    // Every tag 1..=28 round-trips; 0 and 29..=255 are refused.
    assert_eq!(
        ControlKind::from_tag(0),
        Err(ControlError::UnknownTag { tag: 0 })
    );
    assert_eq!(
        ControlKind::from_tag(29),
        Err(ControlError::UnknownTag { tag: 29 })
    );
    for (i, &kind) in ControlKind::ALL.iter().enumerate() {
        let tag = (i + 1) as u8;
        assert_eq!(kind as u8, tag);
        assert_eq!(ControlKind::from_tag(tag), Ok(kind));
        assert_eq!(CONTROL_ROLES[i].0, kind);
        assert_eq!(kind.allowed_senders(), CONTROL_ROLES[i].1);
    }

    // Host-only messages refuse SlotOwner, LeavingSlotOwner, and Watcher.
    let host_only = [
        ControlKind::Welcome,
        ControlKind::Refused,
        ControlKind::MatchStart,
        ControlKind::Seat,
        ControlKind::DropQuery,
        ControlKind::DropAt,
        ControlKind::JoinAt,
        ControlKind::JoinRefused,
        ControlKind::SpectateAccept,
        ControlKind::HistoryChunk,
        ControlKind::StateChunk,
        ControlKind::Ended,
    ];
    for kind in host_only {
        let policy = kind.allowed_senders();
        assert_eq!(policy, AllowedSenders::HostOnly, "{kind:?}");
        assert!(policy.permits(SenderKind::Host, false));
        assert!(!policy.permits(SenderKind::SlotOwner, true));
        assert!(!policy.permits(SenderKind::LeavingSlotOwner, true));
        assert!(!policy.permits(SenderKind::Watcher, true));
    }

    // Any-peer messages permit Host, SlotOwner, LeavingSlotOwner, and Watcher.
    let any_peer = [
        ControlKind::Hello,
        ControlKind::Ready,
        ControlKind::Leave,
        ControlKind::Suspend,
        ControlKind::Resume,
        ControlKind::SpectateRequest,
        ControlKind::HistoryRequest,
        ControlKind::JoinRequest,
    ];
    for kind in any_peer {
        let policy = kind.allowed_senders();
        assert_eq!(policy, AllowedSenders::AnyPeer, "{kind:?}");
        for sender in [
            SenderKind::Host,
            SenderKind::SlotOwner,
            SenderKind::LeavingSlotOwner,
            SenderKind::Watcher,
        ] {
            assert!(policy.permits(sender, true));
            assert!(policy.permits(sender, false));
        }
    }

    // Slot-owner-only messages refuse watchers.
    let owner_only = [
        ControlKind::Checksum,
        ControlKind::Desync,
        ControlKind::ReplayChunk,
        ControlKind::RecordDigest,
        ControlKind::DropSuspect,
        ControlKind::DropReply,
    ];
    for kind in owner_only {
        let policy = kind.allowed_senders();
        assert_eq!(policy, AllowedSenders::SlotOwnerOnly, "{kind:?}");
        assert!(policy.permits(SenderKind::Host, false));
        assert!(policy.permits(SenderKind::SlotOwner, true));
        assert!(!policy.permits(SenderKind::Watcher, true));
    }

    // InputRequest: host or member (current slot owner), never watcher.
    let req = ControlKind::InputRequest.allowed_senders();
    assert_eq!(req, AllowedSenders::HostOrMember);
    assert!(req.permits(SenderKind::Host, false));
    assert!(req.permits(SenderKind::SlotOwner, true));
    assert!(!req.permits(SenderKind::Watcher, true));

    // InputReply: host to members, or current/leaving slot owner to host only (rules 17 & 36).
    let rep = ControlKind::InputReply.allowed_senders();
    assert_eq!(rep, AllowedSenders::HostOrReplyingOwner);
    assert!(rep.permits(SenderKind::Host, false));
    assert!(rep.permits(SenderKind::SlotOwner, true));
    assert!(rep.permits(SenderKind::LeavingSlotOwner, true));
    assert!(!rep.permits(SenderKind::SlotOwner, false));
    assert!(!rep.permits(SenderKind::Watcher, true));
}
