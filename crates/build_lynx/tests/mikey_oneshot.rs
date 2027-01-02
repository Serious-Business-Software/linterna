//! Regression tests for one-shot Mikey timers without reload (`LYNX-s1-11`).

use build_lynx::emu::mikey::Mikey;

#[test]
fn one_shot_timer_fires_once() {
    let mut m = Mikey::new();
    m.write_reg(0xFD04, 3);
    m.write_reg(0xFD06, 3);
    m.write_reg(0xFD05, 0x88); // enable, IRQ, no reload, 1 us
    let mut fired = 0;
    for _ in 0..100 {
        m.advance(16);
        if m.int_status & 2 != 0 {
            fired += 1;
            m.write_reg(0xFD80, 2);
        }
    }
    assert_eq!(fired, 1);
}

#[test]
fn one_shot_timer_rearms_only_after_done_bit_reset() {
    let mut m = Mikey::new();
    m.write_reg(0xFD04, 2);
    m.write_reg(0xFD06, 2);
    m.write_reg(0xFD05, 0x88); // enable, IRQ, no reload, 1 us
    m.advance(16 * 10);
    assert_ne!(m.int_status & 2, 0);
    m.write_reg(0xFD80, 2);
    // Still done -> must NOT fire again even if count is reloaded without resetting done.
    m.write_reg(0xFD06, 1);
    m.advance(16 * 10);
    assert_eq!(m.int_status & 2, 0);
    // Reset timer-done via ctrl_a bit 6 (0x40) -> fires once more.
    m.write_reg(0xFD06, 1);
    m.write_reg(0xFD05, 0xC8);
    m.advance(16 * 10);
    assert_ne!(m.int_status & 2, 0);
}
