//! Browser touch capture: DOM names, client-to-canvas conversion, and queueing.

use runtime::input::{CanvasMetrics, DeviceEvent, HostEvent, TouchPhase};
use web::touch::{BrowserTouch, TouchQueue, event_phase, reports};

fn queue() -> TouchQueue {
    TouchQueue::new(CanvasMetrics::new([640., 400.], [1280, 800]))
}

fn touch(id: i32, client: [f32; 2]) -> BrowserTouch {
    BrowserTouch { id, client }
}

fn device(id: u64, phase: TouchPhase, px: [f32; 2]) -> HostEvent {
    HostEvent::Device(DeviceEvent::Touch { id, phase, px })
}

#[test]
fn dom_touch_names_map_to_phases() {
    assert_eq!(event_phase("touchstart"), Some(TouchPhase::Start));
    assert_eq!(event_phase("touchmove"), Some(TouchPhase::Move));
    assert_eq!(event_phase("touchend"), Some(TouchPhase::End));
    assert_eq!(event_phase("touchcancel"), Some(TouchPhase::Cancel));
    assert_eq!(event_phase("pointerdown"), None);
    assert_eq!(event_phase(""), None);
}

#[test]
fn changed_touches_become_canvas_local_reports() {
    let touches = [
        touch(4, [110., 220.]),
        touch(-1, [0., 0.]),
        touch(5, [10., 20.]),
    ];
    let reports = reports(TouchPhase::Move, &touches, [100., 200.]);
    assert_eq!(reports.len(), 2);
    assert_eq!((reports[0].id, reports[0].phase), (4, TouchPhase::Move));
    assert_eq!(reports[0].css, [10., 20.]);
    assert_eq!((reports[1].id, reports[1].phase), (5, TouchPhase::Move));
    assert_eq!(reports[1].css, [-90., -180.]);
}

#[test]
fn queued_touches_scale_to_drawable_pixels() {
    let mut queue = queue();
    queue.touch(TouchPhase::Start, &[touch(2, [100., 120.])], [40., 40.]);
    queue.touch(TouchPhase::Move, &[touch(2, [110., 130.])], [40., 40.]);
    let mut out = vec![];
    queue.drain(&mut out);
    assert_eq!(
        out,
        [
            device(2, TouchPhase::Start, [120., 160.]),
            device(2, TouchPhase::Move, [140., 180.]),
        ]
    );
    out.clear();
    queue.drain(&mut out);
    assert!(out.is_empty());

    queue.set_metrics(CanvasMetrics::new([640., 400.], [640, 400]));
    queue.touch(TouchPhase::End, &[touch(2, [110., 130.])], [40., 40.]);
    queue.drain(&mut out);
    assert_eq!(out, [device(2, TouchPhase::End, [70., 90.])]);
}

#[test]
fn a_lost_touch_stream_cancels_live_contacts() {
    let mut queue = queue();
    queue.touch(
        TouchPhase::Start,
        &[touch(3, [10., 10.]), touch(4, [20., 20.])],
        [0., 0.],
    );
    let mut out = vec![];
    queue.drain(&mut out);
    out.clear();
    queue.touch(TouchPhase::Cancel, &[touch(3, [10., 10.])], [0., 0.]);
    queue.drain(&mut out);
    assert_eq!(
        out,
        [
            device(3, TouchPhase::Cancel, [20., 20.]),
            device(4, TouchPhase::Cancel, [40., 40.]),
        ]
    );
}

#[test]
fn compatibility_mouse_is_dropped_around_touches() {
    let mut queue = queue();
    assert!(!queue.suppress_mouse(None));
    assert!(!queue.suppress_mouse(Some("mouse")));

    queue.touch(TouchPhase::Start, &[touch(7, [10., 10.])], [0., 0.]);
    assert!(queue.suppress_mouse(None));
    assert!(queue.suppress_mouse(Some("mouse")));
    assert!(queue.suppress_mouse(Some("touch")));

    queue.touch(TouchPhase::End, &[touch(7, [10., 10.])], [0., 0.]);
    assert!(queue.suppress_mouse(None));
    assert!(!queue.suppress_mouse(Some("mouse")));
    assert!(queue.suppress_mouse(Some("touch")));

    let mut out = vec![];
    queue.drain(&mut out);
    assert!(!queue.suppress_mouse(None));
    assert_eq!(out.len(), 2);
}
