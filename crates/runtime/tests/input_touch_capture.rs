//! Browser touch capture: canvas scaling, cancellation, and compatibility mouse suppression.

use runtime::input::{CanvasMetrics, DeviceEvent, TouchCapture, TouchPhase as P, TouchReport};

fn touch(id: u64, phase: P, px: [f32; 2]) -> DeviceEvent {
    DeviceEvent::Touch { id, phase, px }
}

fn report(id: u64, phase: P, css: [f32; 2]) -> TouchReport {
    TouchReport { id, phase, css }
}

fn capture() -> TouchCapture {
    TouchCapture::new(CanvasMetrics::new([1280., 800.], [2560, 1600]))
}

#[test]
fn css_points_scale_to_drawable_pixels() {
    let metrics = CanvasMetrics::new([1280., 800.], [2560, 1600]);
    assert_eq!(metrics.drawable_px([15., 20.]), Some([30., 40.]));
    assert_eq!(metrics.drawable_px([1279.5, 0.]), Some([2559., 0.]));
    assert_eq!(metrics.drawable_px([f32::NAN, 0.]), None);
    assert_eq!(metrics.drawable_px([0., f32::INFINITY]), None);
    assert_eq!(metrics.drawable_px([-1., 0.]), None);
    assert_eq!(
        CanvasMetrics::new([0., 800.], [2560, 1600]).drawable_px([0., 0.]),
        None
    );
    assert_eq!(
        CanvasMetrics::new([1280., 800.], [0, 1600]).drawable_px([0., 0.]),
        None
    );
}

#[test]
fn touch_reports_queue_scaled_events_in_order() {
    let mut capture = capture();
    let mut out = vec![];
    capture.ingest(
        &[
            report(4, P::Start, [10., 20.]),
            report(5, P::Start, [30., 40.]),
        ],
        &mut out,
    );
    assert_eq!(
        out,
        [
            touch(4, P::Start, [20., 40.]),
            touch(5, P::Start, [60., 80.])
        ]
    );
    assert!(capture.is_live(4) && capture.is_live(5));

    out.clear();
    capture.ingest(
        &[
            report(4, P::Move, [11., 22.]),
            report(5, P::End, [30., 40.]),
        ],
        &mut out,
    );
    assert_eq!(
        out,
        [touch(4, P::Move, [22., 44.]), touch(5, P::End, [60., 80.])]
    );
    assert!(capture.is_live(4) && !capture.is_live(5));

    out.clear();
    capture.ingest(&[report(5, P::Move, [1., 1.])], &mut out);
    assert!(out.is_empty());
    capture.ingest(&[report(4, P::End, [11., 22.])], &mut out);
    assert_eq!(out, [touch(4, P::End, [22., 44.])]);
    assert!(!capture.is_live(4));
}

#[test]
fn touch_cancel_cancels_every_live_contact() {
    let mut capture = capture();
    let mut out = vec![];
    capture.ingest(
        &[
            report(3, P::Start, [10., 10.]),
            report(4, P::Start, [20., 20.]),
            report(3, P::End, [10., 10.]),
        ],
        &mut out,
    );
    out.clear();
    capture.ingest(&[report(4, P::Cancel, [20., 20.])], &mut out);
    assert_eq!(out, [touch(4, P::Cancel, [40., 40.])]);
    assert!(!capture.is_live(4));

    out.clear();
    capture.cancel(&mut out);
    assert!(out.is_empty());

    capture.ingest(&[report(6, P::Start, [10., 10.])], &mut out);
    out.clear();
    capture.cancel(&mut out);
    assert_eq!(out, [touch(6, P::Cancel, [20., 20.])]);
    assert!(!capture.is_live(6));
}

#[test]
fn invalid_coordinates_drop_starts_and_cancel_live_contacts() {
    let mut capture = capture();
    let mut out = vec![];
    capture.ingest(&[report(1, P::Start, [f32::NAN, 0.])], &mut out);
    assert!(out.is_empty() && !capture.is_live(1));

    capture.ingest(&[report(2, P::Start, [10., 10.])], &mut out);
    out.clear();
    capture.ingest(&[report(2, P::Move, [0., f32::NAN])], &mut out);
    assert_eq!(out, [touch(2, P::Cancel, [20., 20.])]);
    assert!(!capture.is_live(2));

    out.clear();
    capture.ingest(&[report(9, P::Move, [10., 10.])], &mut out);
    assert!(out.is_empty());
}

#[test]
fn compatibility_mouse_events_are_suppressed() {
    let mut capture = capture();
    assert!(capture.suppress_mouse(Some("touch"), false));
    assert!(capture.suppress_mouse(Some("mouse"), true));
    assert!(!capture.suppress_mouse(Some("mouse"), false));
    assert!(!capture.suppress_mouse(None, false));

    let mut out = vec![];
    capture.ingest(&[report(1, P::Start, [10., 10.])], &mut out);
    assert!(capture.suppress_mouse(Some("mouse"), false));
    assert!(capture.suppress_mouse(None, false));

    capture.ingest(&[report(1, P::End, [10., 10.])], &mut out);
    assert!(!capture.suppress_mouse(Some("mouse"), false));
    assert!(!capture.suppress_mouse(None, false));
    assert!(capture.suppress_mouse(Some("mouse"), true));
}
