use app::gfx::pick_present_mode as pick;
use app::stats::format_title;
use wgpu::PresentMode::{Fifo, Immediate, Mailbox};

#[test]
fn uncapped_prefers_immediate_then_mailbox_then_fifo() {
    assert_eq!(pick(&[Fifo, Mailbox, Immediate], true), Immediate);
    assert_eq!(pick(&[Fifo, Mailbox], true), Mailbox);
    assert_eq!(pick(&[Fifo], true), Fifo);
    assert_eq!(pick(&[Fifo, Mailbox, Immediate], false), Fifo);
}

#[test]
fn the_title_shows_alive_frame_times_tick_and_camera() {
    let t = format_title(99_751, 8_300_000, 12_700_000, 5.84, "arena");
    assert_eq!(
        t,
        "Linterna  99751 alive  frame 8.3 / 12.7 ms  tick 5.8 ms  arena"
    );
}
