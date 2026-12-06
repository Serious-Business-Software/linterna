use app::clock::{TickClock, WINDOWED_MAX_TICKS};

const STEP_60HZ: u64 = 16_666_666;

/// Runs `frames` frames where each tick costs `tick_ns` of wall time, drawing costs `draw_ns` and a frame lasts at
/// least `vsync_ns`; returns the most ticks seen in one frame and the largest backlog (whole ticks still due after a
/// frame).
fn simulate(
    c: &mut TickClock,
    frames: u32,
    tick_ns: u64,
    draw_ns: u64,
    vsync_ns: u64,
) -> (u32, u64) {
    let (mut most, mut backlog) = (0, 0);
    let mut elapsed = vsync_ns.max(draw_ns);
    for _ in 0..frames {
        let (ticks, frac) = c.advance(elapsed);
        assert!((0.0..1.0).contains(&frac), "fraction {frac}");
        most = most.max(ticks);
        backlog = backlog.max(c.backlog_ns() / STEP_60HZ);
        elapsed = (u64::from(ticks) * tick_ns + draw_ns).max(vsync_ns);
    }
    (most, backlog)
}

#[test]
fn the_windowed_cap_is_two() {
    assert_eq!(WINDOWED_MAX_TICKS, 2);
}

#[test]
fn a_slow_tick_dilates_time_instead_of_building_a_backlog() {
    let mut c = TickClock::with_max_ticks(60, WINDOWED_MAX_TICKS);
    // 100 ms per tick against a 16.7 ms step: six times slower than real time.
    let (most, backlog) = simulate(&mut c, 300, 100_000_000, 2_000_000, 16_666_667);
    assert_eq!(most, WINDOWED_MAX_TICKS);
    assert_eq!(backlog, 0, "the backlog beyond the cap is never kept");
    let r = c.ratio();
    assert!(r < 1.0, "ratio {r}");
    // Two 16.7 ms ticks of game time per 202 ms frame.
    assert!(
        (r - 2.0 * STEP_60HZ as f64 / 202e6).abs() < 0.03,
        "ratio {r}"
    );
}

#[test]
fn a_one_frame_hitch_costs_game_time_but_recovers() {
    let mut c = TickClock::with_max_ticks(60, 2);
    simulate(&mut c, 120, 1_000_000, 2_000_000, 16_666_667);
    let (ticks, _) = c.advance(500_000_000);
    assert_eq!(ticks, 2);
    assert_eq!(c.advance(STEP_60HZ).0, 1);
}

#[test]
fn at_normal_speed_the_ratio_is_one_and_the_cap_is_never_hit() {
    let mut c = TickClock::with_max_ticks(60, WINDOWED_MAX_TICKS);
    // A 60 Hz display, ticks that take 3 ms.
    let (most, _) = simulate(&mut c, 600, 3_000_000, 2_000_000, 16_666_667);
    assert!(most < WINDOWED_MAX_TICKS, "most ticks in a frame {most}");
    assert_eq!(c.ratio(), 1.0);
    assert_eq!(c.dropped_ns(), 0);
}

#[test]
fn a_120_hz_display_never_drops_time() {
    let mut c = TickClock::with_max_ticks(60, WINDOWED_MAX_TICKS);
    simulate(&mut c, 1200, 3_000_000, 2_000_000, 8_333_333);
    assert_eq!(c.ratio(), 1.0);
    assert_eq!(c.dropped_ns(), 0);
}

#[test]
fn the_ratio_returns_to_one_after_the_slowdown_ends() {
    let mut c = TickClock::with_max_ticks(60, WINDOWED_MAX_TICKS);
    simulate(&mut c, 50, 100_000_000, 2_000_000, 16_666_667);
    assert!(c.ratio() < 1.0);
    simulate(&mut c, 300, 1_000_000, 2_000_000, 16_666_667);
    assert_eq!(c.ratio(), 1.0);
}

#[test]
fn dropped_and_real_time_add_up() {
    let mut c = TickClock::with_max_ticks(60, 2);
    c.advance(10 * STEP_60HZ);
    assert_eq!(c.real_ns(), 10 * STEP_60HZ);
    assert_eq!(c.dropped_ns(), 8 * STEP_60HZ);
}
