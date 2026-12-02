//! The pure helpers reached through the runtime crate rather than the app tool.

use fixed::{Fx, WorldPos};
use runtime::clock::TickClock;
use runtime::game_keys::{GameKeys, axis_from_keys};
use runtime::keys::Keys;
use runtime::stats::{FrameStats, format_title};
use runtime::view::lerp_pos;
use winit::keyboard::KeyCode;

#[test]
fn the_clock_runs_one_tick_after_one_sixtieth_of_a_second() {
    let mut c = TickClock::new(60);
    assert_eq!(c.advance(16_666_667).0, 1);
}

#[test]
fn frame_stats_summarise_the_window() {
    let mut s = FrameStats::default();
    for ms in 1..=100u64 {
        s.record(ms * 1_000_000);
    }
    assert_eq!(s.summary().median_ns, 50_000_000);
}

#[test]
fn the_title_shows_alive_frame_tick_and_camera() {
    assert_eq!(
        format_title(3, 8_500_000, 12_000_000, 1.5, "cam"),
        "Linterna  3 alive  frame 8.5 / 12.0 ms  tick 1.5 ms  cam"
    );
}

#[test]
fn lerp_at_zero_is_the_start() {
    let a = WorldPos {
        chunk: [0, 0],
        local: [Fx::from_int(1000), Fx::ZERO],
    };
    let b = WorldPos {
        chunk: [1, 0],
        local: [Fx::from_int(40), Fx::ZERO],
    };
    assert_eq!(lerp_pos(a, b, 0.0), a);
}

#[test]
fn a_held_movement_key_overrides_the_script() {
    let mut k = Keys::default();
    assert!(k.press(KeyCode::KeyD, true));
    assert_eq!(k.override_input(), Some([1, 0]));
}

#[test]
fn opposite_axis_keys_cancel_and_one_key_moves() {
    assert_eq!(axis_from_keys(true, false), -1);
    assert_eq!(axis_from_keys(true, true), 0);
    let mut k = GameKeys::default();
    assert!(k.press(KeyCode::KeyW, true));
    assert_eq!(k.inputs().players[0].axis[1], 1);
}
