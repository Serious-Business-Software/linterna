//! OP-17: a page drops relay messages over 16 KiB instead of queueing them: a datagram is dropped and counted, a
//! text frame closes the socket.

use netplay::lobby::SocketEvent;
use web::online::{MAX_MESSAGE_BYTES, SocketQueue};

fn drained(queue: &mut SocketQueue) -> Vec<SocketEvent> {
    let mut out = Vec::new();
    queue.drain_into(&mut out);
    out
}

#[test]
fn a_datagram_over_the_limit_is_dropped_and_counted() {
    let mut q = SocketQueue::new();
    q.push(SocketEvent::Binary(vec![1; MAX_MESSAGE_BYTES + 1]));
    q.push(SocketEvent::Binary(vec![2; MAX_MESSAGE_BYTES]));
    assert_eq!(q.dropped(), 1);
    assert_eq!(
        drained(&mut q),
        vec![SocketEvent::Binary(vec![2; MAX_MESSAGE_BYTES])]
    );
    assert!(!q.is_closed());
}

#[test]
fn a_text_frame_over_the_limit_closes_the_queue() {
    let mut q = SocketQueue::new();
    q.push(SocketEvent::Text("x".repeat(MAX_MESSAGE_BYTES + 1)));
    q.push(SocketEvent::Text("after".into()));
    assert!(q.is_closed());
    match drained(&mut q).as_slice() {
        [SocketEvent::Closed(reason)] => assert!(reason.contains("16 KiB"), "{reason}"),
        other => panic!("expected one close, got {} events", other.len()),
    }
}

#[test]
fn too_big_reported_before_copying_acts_the_same() {
    let mut q = SocketQueue::new();
    q.too_big(false);
    assert_eq!(q.dropped(), 1);
    assert!(q.is_empty());
    q.too_big(true);
    assert!(q.is_closed());
    q.too_big(false);
    assert_eq!(q.dropped(), 1, "nothing counts after a close");
}
