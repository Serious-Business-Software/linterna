//! Two fingers turning the mouse wheel in the browser, for a game that sets `Game::TOUCH` to
//! `TouchMode::PointerAndPinch`: as on a phone, at the canvas's own scale, and with no click.

use runtime::input::{CanvasMetrics, DeviceEvent, HostEvent, TouchPhase};
use web::touch::{BrowserTouch, TouchQueue};

fn drained(queue: &mut TouchQueue) -> Vec<HostEvent> {
    let mut out = vec![];
    queue.drain(&mut out);
    out
}

#[test]
fn two_fingers_turn_the_wheel_at_any_canvas_scale() {
    for scale in [1u32, 3] {
        let mut q = TouchQueue::pinch(CanvasMetrics::new([400., 800.], [400 * scale, 800 * scale]));
        let mut touch = |phase, id, x: f32| {
            let client = [x, 100.];
            q.touch(phase, &[BrowserTouch { id, client }], [0., 0.]);
            drained(&mut q)
        };
        touch(TouchPhase::Start, 1, 100.);
        touch(TouchPhase::Start, 2, 110.);
        assert_eq!(touch(TouchPhase::Move, 2, 145.), [], "scale {scale}");
        let middle = [125. * scale as f32, 100. * scale as f32];
        assert_eq!(
            touch(TouchPhase::Move, 2, 150.),
            [
                HostEvent::Device(DeviceEvent::Pointer(middle)),
                HostEvent::Device(DeviceEvent::WheelLines(1.)),
            ]
        );
        assert_eq!(touch(TouchPhase::End, 2, 150.), []);
        assert_eq!(touch(TouchPhase::End, 1, 100.), []);
    }
}
