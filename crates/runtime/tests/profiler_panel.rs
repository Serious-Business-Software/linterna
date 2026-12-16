//! Profiler panel drawing and F4 view switching on `DebugOverlay`: F4 switches to the profiler
//! view only while the overlay is shown, respects `Game::DEBUG_OVERLAY_KEY`, and drawing the
//! profiler panel leaves game items intact with unique screen-space ids.

use fixed::{Fx, WorldPos};
use game::profile::{ProfileClock, ScopeRecorder};
use game::{Color, DrawItem, DrawList, Space};
use runtime::input::{DeviceEvent as D, KeyCode};
use runtime::overlay::{DebugOverlay, OVERLAY_KEY, PROFILER_KEY};
use runtime::profiler::{MAX_PANEL_SCOPES, PROFILER_DRAW_ID, Profiler};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

#[test]
fn f4_switches_to_profiler_only_while_overlay_is_shown() {
    assert_eq!(OVERLAY_KEY, KeyCode::F3);
    assert_eq!(PROFILER_KEY, KeyCode::F4);

    let mut overlay = DebugOverlay::new(false, true);
    assert!(!overlay.is_profiler());
    assert!(
        !overlay.takes(&D::Key(KeyCode::F4, true)),
        "F4 goes to the game while the overlay is hidden"
    );
    assert!(!overlay.is_profiler());

    assert!(overlay.takes(&D::Key(KeyCode::F3, true)));
    assert!(overlay.takes(&D::Key(KeyCode::F3, false)));
    assert!(overlay.is_shown());

    assert!(overlay.takes(&D::Key(KeyCode::F4, true)));
    assert!(overlay.is_profiler());
    assert!(
        overlay.takes(&D::Key(KeyCode::F4, true)),
        "held F4 repeats stay consumed and toggle once"
    );
    assert!(overlay.is_profiler());
    assert!(overlay.takes(&D::Key(KeyCode::F4, false)));

    // Hide overlay while F4 is held, then release F4: release is still consumed.
    assert!(overlay.takes(&D::Key(KeyCode::F4, true)));
    assert!(!overlay.is_profiler());
    assert!(overlay.takes(&D::Key(KeyCode::F3, true)));
    assert!(!overlay.is_shown());
    assert!(overlay.takes(&D::Key(KeyCode::F4, false)));
    assert!(!overlay.takes(&D::Key(KeyCode::F4, true)));

    let mut off = DebugOverlay::new(true, false);
    assert!(!off.takes(&D::Key(KeyCode::F4, true)));
    off.toggle_profiler();
    assert!(off.is_profiler());
    off.set_profiler(false);
    assert!(!off.is_profiler());
    off.set_shown(false);
    assert!(!off.is_shown());
}

#[test]
fn profiler_panel_draws_in_screen_space_without_touching_game_items() {
    struct FakeClock(AtomicU64);
    impl ProfileClock for FakeClock {
        fn now_ns(&self) -> u64 {
            self.0.fetch_add(50_000, Ordering::Relaxed)
        }
    }

    let mut recorder = ScopeRecorder::new(Arc::new(FakeClock(AtomicU64::new(0))));
    let mut profiler = Profiler::with_window(4);
    let names: [&'static str; 23] = [
        "s0", "s1", "s2", "s3", "s4", "s5", "s6", "s7", "s8", "s9", "s10", "s11", "s12", "s13",
        "s14", "s15", "s16", "s17", "s18", "s19", "s20", "s21", "s22",
    ];
    for tick in 0..4u32 {
        recorder.reset();
        recorder.scope("tick", |r| {
            for &name in &names {
                r.scope(name, |_| {});
            }
        });
        profiler.record_tick(tick, 2_000_000, recorder.take_profile());
    }

    let mut list = DrawList::default();
    list.push(
        9,
        false,
        DrawItem::Circle {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            radius: Fx::ONE,
            color: Color::Green,
        },
    );
    let before = list.items().to_vec();
    profiler.summary().draw(&mut list);

    assert_eq!(list.items()[0], before[0]);
    assert!(list.duplicate_ids().is_empty());
    // 1 game item + 1 backing + 1 header + MAX_PANEL_SCOPES scope rows + 1 truncation line.
    assert_eq!(list.items().len(), 1 + 1 + 1 + MAX_PANEL_SCOPES + 1);
    for (i, (id, snap, _)) in list.items().iter().enumerate().skip(1) {
        assert_eq!(list.space(i), Space::Screen);
        assert_eq!(*id, PROFILER_DRAW_ID + (i as u32 - 1));
        assert!(*snap);
    }
    let last_text = match &list.items().last().unwrap().2 {
        DrawItem::Text { text, .. } => text.as_str(),
        other => panic!("expected truncation text, got {other:?}"),
    };
    assert!(last_text.contains("... (+4 more)"));
}
