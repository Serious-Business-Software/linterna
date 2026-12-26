//! The browser player tells a game that the player touches (TC-11). In a mode where a finger is the pointer the queue
//! hands on mouse events only, so it says itself whether they came from a finger.

use runtime::input::{CanvasMetrics, TouchPhase};
use web::touch::{BrowserTouch, TouchQueue};

#[test]
fn a_queue_says_whether_a_finger_was_used_since_the_last_frame() {
    let metrics = CanvasMetrics::new([640., 360.], [1280, 720]);
    let queues = [
        TouchQueue::new(metrics),
        TouchQueue::pointer(metrics),
        TouchQueue::pinch(metrics),
        TouchQueue::with_fingers(metrics),
    ];
    for mut queue in queues {
        assert!(!queue.touched());
        let finger = BrowserTouch {
            id: 1,
            client: [50., 50.],
        };
        queue.touch(TouchPhase::Start, &[finger], [0., 0.]);
        assert!(queue.touched());
        queue.drain(&mut Vec::new());
        assert!(!queue.touched());
    }
}

#[test]
fn a_release_that_waits_for_the_next_frame_is_still_a_finger() {
    let mut queue = TouchQueue::pointer(CanvasMetrics::new([640., 360.], [1280, 720]));
    let finger = BrowserTouch {
        id: 1,
        client: [50., 50.],
    };
    queue.touch(TouchPhase::Start, &[finger], [0., 0.]);
    queue.touch(TouchPhase::End, &[finger], [0., 0.]);
    queue.drain(&mut Vec::new());
    assert!(queue.touched(), "the release is still to come");
    let mut release = Vec::new();
    queue.drain(&mut release);
    assert!(!release.is_empty() && !queue.touched());
}
