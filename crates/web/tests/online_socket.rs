//! OP-9a: the queue a browser WebSocket's callbacks feed keeps order, drops datagrams past its cap and counts them,
//! closes rather than lose a room frame, and accepts nothing after a close; room URLs check the code first.

use netplay::lobby::{RoomTarget, SocketEvent};
use web::online::{MAX_QUEUED_EVENTS, SocketQueue, room_url};

fn drained(queue: &mut SocketQueue) -> Vec<SocketEvent> {
    let mut out = Vec::new();
    queue.drain_into(&mut out);
    out
}

#[test]
fn events_come_out_in_the_order_they_arrived() {
    let mut queue = SocketQueue::new();
    queue.push(SocketEvent::Open);
    queue.push(SocketEvent::Text("a".into()));
    queue.push(SocketEvent::Binary(vec![1, 2]));
    queue.push(SocketEvent::Text("b".into()));
    let expected = vec![
        SocketEvent::Open,
        SocketEvent::Text("a".into()),
        SocketEvent::Binary(vec![1, 2]),
        SocketEvent::Text("b".into()),
    ];
    assert_eq!(drained(&mut queue), expected);
    assert!(queue.is_empty());
    assert_eq!(drained(&mut queue), Vec::new());
}

#[test]
fn datagrams_past_the_cap_are_dropped_and_counted() {
    let mut queue = SocketQueue::new();
    for i in 0..MAX_QUEUED_EVENTS + 10 {
        queue.push(SocketEvent::Binary(vec![(i % 251) as u8]));
    }
    assert_eq!(queue.len(), MAX_QUEUED_EVENTS);
    assert_eq!(queue.dropped(), 10);
    assert!(!queue.is_closed());
    let out = drained(&mut queue);
    assert_eq!(out.first(), Some(&SocketEvent::Binary(vec![0])));
    assert_eq!(out.len(), MAX_QUEUED_EVENTS);
    queue.push(SocketEvent::Binary(vec![9]));
    assert_eq!(drained(&mut queue), vec![SocketEvent::Binary(vec![9])]);
}

#[test]
fn a_text_frame_past_the_cap_closes_instead_of_vanishing() {
    let mut queue = SocketQueue::new();
    for _ in 0..MAX_QUEUED_EVENTS {
        queue.push(SocketEvent::Binary(vec![1]));
    }
    queue.push(SocketEvent::Text(
        "{\"type\":\"member_left\",\"peer\":2}".into(),
    ));
    assert!(queue.is_closed());
    let out = drained(&mut queue);
    assert_eq!(out.len(), MAX_QUEUED_EVENTS + 1);
    assert!(matches!(out.last(), Some(SocketEvent::Closed(reason)) if reason.contains("behind")));
}

#[test]
fn nothing_is_queued_after_a_close() {
    let mut queue = SocketQueue::new();
    queue.push(SocketEvent::Open);
    queue.push(SocketEvent::Closed(
        "closed by the relay (code 1000)".into(),
    ));
    queue.push(SocketEvent::Text("late".into()));
    queue.push(SocketEvent::Binary(vec![1]));
    queue.push(SocketEvent::Closed("again".into()));
    let expected = vec![
        SocketEvent::Open,
        SocketEvent::Closed("closed by the relay (code 1000)".into()),
    ];
    assert_eq!(drained(&mut queue), expected);
    assert_eq!(queue.dropped(), 0);
}

#[test]
fn room_urls_check_the_code_before_it_reaches_the_path() {
    let base = "wss://relay.example/";
    assert_eq!(
        room_url(base, &RoomTarget::Create).unwrap(),
        "wss://relay.example/v1/rooms/new"
    );
    assert_eq!(
        room_url("ws://127.0.0.1:9300", &RoomTarget::Join("k7m-q2x".into())).unwrap(),
        "ws://127.0.0.1:9300/v1/rooms/K7MQ2X"
    );
    for bad in ["", "K7MQ2", "K7MQ2XX", "K7M/Q2", "../../x", "O0O0O0"] {
        let err = room_url(base, &RoomTarget::Join(bad.into())).unwrap_err();
        assert!(err.contains("not a join code"), "{bad}: {err}");
    }
}
