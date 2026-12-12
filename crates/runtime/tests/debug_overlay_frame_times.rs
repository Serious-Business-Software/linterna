//! The debug overlay's frame times (QW-1): frames per second and the median sim, draw and audio time of a frame,
//! as a one-line panel under the stats panel.

use game::{DrawItem, DrawList, Space};
use runtime::overlay::{
    DRAW_ID, FrameTimes, OverlayMeter, OverlayStats, TIMES_DRAW_ID, panel_height,
};

/// 61 frames of 16.67 ms, each running two ticks of 250 us, drawing in 1.2 ms and spending 2 x 25 us in audio.
fn steady() -> OverlayMeter {
    let mut meter = OverlayMeter::default();
    for _ in 0..61 {
        meter.tick(250_000);
        meter.audio(25_000);
        meter.tick(250_000);
        meter.audio(25_000);
        meter.draw(1_200_000);
        meter.frame(16_666_667);
    }
    meter
}

#[test]
fn the_meter_sums_each_frame_and_counts_frames_a_second() {
    assert_eq!(
        steady().times(),
        FrameTimes {
            fps: 60,
            sim_ns: 500_000,
            draw_ns: 1_200_000,
            audio_ns: 50_000,
        }
    );
    let stats = steady().stats(7, Default::default(), 3);
    assert_eq!(
        stats.tick_ns, 250_000,
        "the stats panel still shows one tick"
    );
    assert_eq!(stats.ticks_per_second, 120);
}

#[test]
fn a_frame_with_no_ticks_records_zero_sim_and_audio() {
    let mut meter = steady();
    for _ in 0..600 {
        meter.draw(1_000_000);
        meter.frame(16_666_667);
    }
    let times = meter.times();
    assert_eq!(
        (times.sim_ns, times.audio_ns, times.draw_ns),
        (0, 0, 1_000_000)
    );
}

#[test]
fn fps_waits_for_a_full_second() {
    let mut meter = OverlayMeter::default();
    for _ in 0..59 {
        meter.frame(16_666_667);
    }
    assert_eq!(meter.times().fps, 0, "59 frames are under a second");
    meter.frame(16_666_667);
    assert_eq!(meter.times().fps, 60);
}

#[test]
fn the_line_reads_the_times() {
    assert_eq!(
        steady().times().line(),
        "60 fps; sim 0.50 ms, draw 1.20 ms, audio 0.05 ms a frame"
    );
    assert_eq!(
        FrameTimes::default().line(),
        "0 fps; sim 0.00 ms, draw 0.00 ms, audio 0.00 ms a frame"
    );
}

#[test]
fn the_times_panel_sits_under_the_stats_panel() {
    let mut list = DrawList::default();
    OverlayStats::default().draw(&mut list);
    let before = list.items().to_vec();
    steady().times().draw(&mut list);
    let items = list.items();
    assert_eq!(items.len(), before.len() + 2, "a backing and one line");
    assert_eq!(&items[..before.len()], &before[..]);
    assert!(list.duplicate_ids().is_empty());
    for (i, (id, snap, _)) in items.iter().enumerate().skip(before.len()) {
        assert_eq!(list.space(i), Space::Screen);
        assert_eq!(*id, TIMES_DRAW_ID + (i - before.len()) as u32);
        assert!(*id > DRAW_ID + 4);
        assert!(*snap);
    }
    let DrawItem::Fill { center, half, .. } = &items[before.len()].2 else {
        panic!("the backing is a fill")
    };
    let top = center.local[1].sub(half.y);
    assert_eq!(top, fixed::Fx::from_int(8 + panel_height(4) + 4));
    let DrawItem::Fill {
        center: first,
        half: first_half,
        ..
    } = &before[0].2
    else {
        panic!("the stats panel's backing is a fill")
    };
    let first_bottom = first.local[1].add(first_half.y);
    assert_eq!(top, first_bottom.add(fixed::Fx::from_int(4)));
    let DrawItem::Text { text, .. } = &items[before.len() + 1].2 else {
        panic!("the line is text")
    };
    assert_eq!(text, &steady().times().line());
}

#[test]
fn draw_time_adds_up_over_a_frame() {
    let mut meter = OverlayMeter::default();
    meter.tick(250_000);
    meter.draw(300_000);
    meter.tick(250_000);
    meter.draw(300_000);
    meter.draw(600_000);
    meter.frame(16_666_667);
    assert_eq!(meter.times().draw_ns, 1_200_000);
}

#[test]
fn a_skipped_frame_adds_nothing_to_the_next() {
    let mut meter = OverlayMeter::default();
    meter.tick(9_000_000);
    meter.audio(9_000_000);
    meter.draw(9_000_000);
    meter.skip_frame();
    meter.tick(250_000);
    meter.audio(25_000);
    meter.draw(1_000_000);
    meter.frame(16_666_667);
    let times = meter.times();
    assert_eq!(
        (times.sim_ns, times.audio_ns, times.draw_ns),
        (250_000, 25_000, 1_000_000)
    );
}
