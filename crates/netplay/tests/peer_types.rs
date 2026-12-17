//! RN-11-1: Peer seam types, LinkCaps, RoomMember, Role, Dest, JoinRole, MatchEnd, Update, and constants.

use netplay::peer::{
    Dest, HANDSHAKE_PING_INTERVAL_MS, HOSTILE_LIMIT, HOSTILE_WINDOW_MS, JoinRole,
    KEEPALIVE_INTERVAL_MS, LinkCaps, MAX_DATAGRAMS_PER_SEC, MAX_INPUT_DATAGRAMS_PER_SEC, MatchEnd,
    NetStatus, READY_DEFAULT_RTT_MS, READY_PING_SAMPLES, READY_PING_TIMEOUT_MS, RTT_WINDOW, Role,
    RoomMember, STALL_WAITING_TICKS, START_READY_TIMEOUT_MS, Update,
};
use netplay::{Group, PeerId};

#[test]
fn peer_seam_types_and_contract_constants() {
    assert_eq!(HANDSHAKE_PING_INTERVAL_MS, 100);
    assert_eq!(READY_PING_SAMPLES, 10);
    assert_eq!(READY_PING_TIMEOUT_MS, 3000);
    assert_eq!(READY_DEFAULT_RTT_MS, 300);
    assert_eq!(START_READY_TIMEOUT_MS, 10_000);
    assert_eq!(RTT_WINDOW, 16);
    assert_eq!(KEEPALIVE_INTERVAL_MS, 100);
    assert_eq!(MAX_INPUT_DATAGRAMS_PER_SEC, 60);
    assert_eq!(MAX_DATAGRAMS_PER_SEC, 200);
    assert_eq!(STALL_WAITING_TICKS, 30);
    assert_eq!(HOSTILE_LIMIT, 100);
    assert_eq!(HOSTILE_WINDOW_MS, 10_000);

    assert!(!LinkCaps::RELAY_ONLY.has_common_direct(LinkCaps::WEBRTC));
    assert!(!LinkCaps::WEBRTC.has_common_direct(LinkCaps::UDP_LAN));
    assert!(
        LinkCaps::WEBRTC
            .union(LinkCaps::UDP_LAN)
            .has_common_direct(LinkCaps::UDP_LAN)
    );

    let member = RoomMember {
        peer: PeerId(1),
        name: "alice".into(),
        slots: 2,
        links: LinkCaps::UDP_LAN,
    };
    let json = serde_json::to_string(&member).unwrap();
    let decoded: RoomMember = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, member);

    let _ = Dest::Group(Group::Players);
    let _ = JoinRole::Join {
        slots: 1,
        token: Some(42),
    };
    let upd = Update::default();
    assert_eq!(upd.ticks_run, 0);
    assert_eq!(upd.reran, 0);
    assert!(upd.remove_members.is_empty());
    assert!(upd.roles.is_empty());
    assert!(upd.ended.is_none());

    let status = NetStatus::default();
    assert!(status.links.is_empty());
    assert!(!status.lobby_lost);
    let _ = MatchEnd::Ended {
        reason: "done".into(),
    };
    let _ = Role::Watcher;
}
