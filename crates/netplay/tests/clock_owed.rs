//! RN-13-1: integer OwedTicks clock with P + 1 cap and slowdown tick discard (rule 19).

use netplay::clock::OwedTicks;

#[test]
fn owed_ticks_exact_integer_cadence_caps_at_p_plus_1_and_discards_slowdown() {
    let mut clock = OwedTicks::new(60, 8);
    assert_eq!(clock.max_owed(), 9);
    assert_eq!(clock.owed(), 0);

    // 60 frames of 16_666_667 ns (~1 second) produces exactly 60 ticks with zero normal drops.
    let mut total = 0u32;
    for _ in 0..60 {
        let due = clock.advance(16_666_667, false);
        clock.consume(due, false, false);
        total += due;
    }
    assert_eq!(total, 60);
    assert_eq!(clock.discarded_normal(), 0);
    assert_eq!(clock.discarded_stalled(), 0);

    // Slowdown discards the skipped tick instead of retaining it in owed or counting it as dropped.
    let due = clock.advance(16_666_667, false);
    assert_eq!(due, 1);
    clock.consume(0, true, false);
    assert_eq!(clock.owed(), 0);
    assert_eq!(clock.slowdown_skipped(), 1);
    assert_eq!(clock.discarded_normal(), 0);

    // 30 seconds of stall discards excess owed ticks above P + 1 = 9 (rule 19, RN-18a case).
    let due_after_stall = clock.advance(30_000_000_000, true);
    assert_eq!(due_after_stall, 9);
    assert_eq!(clock.owed(), 9);
    assert!(clock.discarded_stalled() > 1700);
    assert_eq!(clock.discarded_normal(), 0);

    // With P = 0, max_owed is 1 (one tick per frame).
    let mut p0 = OwedTicks::new(60, 0);
    assert_eq!(p0.max_owed(), 1);
    let due = p0.advance(50_000_000, false);
    assert_eq!(due, 1);
    p0.consume(1, false, false);
    assert_eq!(p0.owed(), 1);
}
