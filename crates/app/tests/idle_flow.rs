use app::gfx::idle_control_flow;
use std::time::{Duration, Instant};
use winit::event_loop::ControlFlow;

#[test]
fn a_visible_window_polls_and_a_minimized_one_waits_for_the_next_tick() {
    let now = Instant::now();
    let period = Duration::from_nanos(16_666_666);
    assert_eq!(idle_control_flow(false, now, period), ControlFlow::Poll);
    assert_eq!(
        idle_control_flow(true, now, period),
        ControlFlow::WaitUntil(now + period)
    );
}
