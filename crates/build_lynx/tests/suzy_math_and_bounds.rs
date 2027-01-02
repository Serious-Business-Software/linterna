//! Regression tests for Suzy low-byte high-clear, math busy/timing, and off-screen wrapping (`LYNX-s1-12`).

use build_lynx::emu::{
    display::Display,
    memory::{DirtyPattern, Memory},
    suzy::Suzy,
};

#[test]
fn low_byte_write_clears_high_byte() {
    let mut s = Suzy::new();
    s.write_reg(0xFC52, 0x34);
    s.write_reg(0xFC53, 0x12);
    s.write_reg(0xFC52, 0x07);
    assert_eq!(s.math_d, 0x0007);
}

#[test]
fn result_is_not_ready_at_once() {
    let mut s = Suzy::new();
    s.write_reg(0xFC52, 3);
    s.write_reg(0xFC53, 0);
    s.write_reg(0xFC54, 5);
    s.write_reg(0xFC55, 0);
    assert!(s.is_busy());
    assert!(
        s.read_reg(0xFC60) != 15 || s.busy_write_faults > 0,
        "result readable while busy, no fault"
    );
}

#[test]
fn sprite_far_off_screen_does_not_panic() {
    let (mut s, mut mem, mut d) = (
        Suzy::new(),
        Memory::new(DirtyPattern::AllFf),
        Display::new(),
    );
    s.hoff = 100;
    s.scbnext = 0x1000;
    mem.write_dram_u16(0x1003, 0);
    mem.write_dram_u16(0x1005, 0);
    mem.write_dram_u16(0x1007, 0x8000);
    mem.write_dram_u16(0x1009, 0);
    s.run_sprite_engine(&mut mem, &mut d, true);
}

#[test]
fn divide_timing_scales_with_leading_zeros_of_divisor() {
    let mut s = Suzy::new();
    // Divisor = 1 (15 leading zeros in u16): 176 + 14 * 15 = 386 ticks.
    s.write_reg(0xFC56, 1);
    s.write_reg(0xFC57, 0);
    for i in 0..4u16 {
        s.write_reg(0xFC60 + i, if i == 0 { 100 } else { 0 });
    }
    assert_eq!(s.math_busy_ticks, 176 + 14 * 15);
    s.advance(s.math_busy_ticks);
    assert_eq!(s.read_reg(0xFC52), 100);

    // Divisor = 0x8000 (0 leading zeros in u16): 176 + 0 = 176 ticks.
    s.write_reg(0xFC56, 0x00);
    s.write_reg(0xFC57, 0x80);
    for i in 0..4u16 {
        s.write_reg(0xFC60 + i, if i == 2 { 1 } else { 0 });
    }
    assert_eq!(s.math_busy_ticks, 176);
}
