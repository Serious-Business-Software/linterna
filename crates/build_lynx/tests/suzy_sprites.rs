//! Suzy math coprocessor and SCB sprite blitter tests.

use build_lynx::emu::display::Display;
use build_lynx::emu::memory::{DirtyPattern, Memory};
use build_lynx::emu::suzy::Suzy;

#[test]
fn suzy_unsigned_multiply_divide_and_hardware_quirks() {
    let mut suzy = Suzy::new();

    // Unsigned 16x16 multiply: 1000 * 500 = 500,000 ($0007A120).
    suzy.write_reg(0xFC92, 0x00); // unsigned mode
    suzy.write_reg(0xFC52, 0xE8); // MATHD lo (1000 = $03E8)
    suzy.write_reg(0xFC53, 0x03);
    suzy.write_reg(0xFC54, 0xF4); // MATHB lo (500 = $01F4)
    suzy.write_reg(0xFC55, 0x01); // triggers multiply
    assert!(suzy.is_busy());
    assert_eq!(
        suzy.read_reg(0xFC92) & 0x81,
        0x80,
        "math must set SPRSYS bit 7 (MATHWORKING), not bit 0 (SPRITEWORKING)"
    );
    suzy.advance(100);
    assert!(!suzy.is_busy());
    let prod = u32::from_le_bytes([
        suzy.read_reg(0xFC60),
        suzy.read_reg(0xFC61),
        suzy.read_reg(0xFC62),
        suzy.read_reg(0xFC63),
    ]);
    assert_eq!(prod, 500_000);

    // Unsigned 32/16 divide: 100,005 / 30 = 3333 rem 15.
    suzy.write_reg(0xFC56, 30);
    suzy.write_reg(0xFC57, 0);
    let dividend = 100_005u32.to_le_bytes();
    for (i, &b) in dividend.iter().enumerate() {
        suzy.write_reg(0xFC60 + i as u16, b);
    }
    suzy.advance(400);
    let quot = u32::from_le_bytes([
        suzy.read_reg(0xFC52),
        suzy.read_reg(0xFC53),
        suzy.read_reg(0xFC54),
        suzy.read_reg(0xFC55),
    ]);
    let rem = u16::from_le_bytes([suzy.read_reg(0xFC6C), suzy.read_reg(0xFC6D)]);
    assert_eq!(quot, 3333);
    assert_eq!(rem, 15);
    assert_eq!(suzy.read_reg(0xFC92) & 0x40, 0);

    // Divide by zero: returns $FFFFFFFF and sets MATH_WARNING (bit 6 of SPRSYS).
    suzy.write_reg(0xFC56, 0);
    suzy.write_reg(0xFC57, 0);
    for i in 0..4u16 {
        suzy.write_reg(0xFC60 + i, 1);
    }
    suzy.advance(400);
    assert_eq!(suzy.math_d, 0xFFFF);
    assert_eq!(suzy.math_b, 0xFFFF);
    assert_ne!(
        suzy.read_reg(0xFC92) & 0x40,
        0,
        "MATH_WARNING must be set on div by 0"
    );
}

#[test]
fn suzy_blits_literal_sprite_to_back_buffer_and_rejects_busy_writes() {
    let mut mem = Memory::new(DirtyPattern::All55);
    let mut disp = Display::new(); // active front = $C000
    let mut suzy = Suzy::new();

    // Point Suzy to back buffer $E000 (under I/O) and SCB at $0400.
    suzy.write_reg(0xFC08, 0x00);
    suzy.write_reg(0xFC09, 0xE0);
    suzy.write_reg(0xFC10, 0x00);
    suzy.write_reg(0xFC11, 0x04);

    // Build a 2x2 literal 4bpp transparent sprite at $0500:
    // Row 0: len=2, byte=0x03 (left=0 transparent, right=3)
    // Row 1: len=2, byte=0x45 (left=4, right=5)
    // End: 0x00
    for (i, &b) in [2u8, 0x03, 2, 0x45, 0].iter().enumerate() {
        mem.write_dram(0x0500 + i as u16, b);
    }

    // SCB at $0400: 4bpp normal transparent (ctl0=0xC4), literal + HV reload (ctl1=0x90),
    // next=0, data=$0500, hpos=2, vpos=1, hsize=$0100, vsize=$0100, identity pen map.
    let scb: [u8; 23] = [
        0xC4, 0x90, 0x00, 0x00, 0x00, 0x00, 0x05, 0x02, 0x00, 0x01, 0x00, 0x00, 0x01, 0x00, 0x01,
        0x01, 0x23, 0x45, 0x67, 0x89, 0xAB, 0xCD, 0xEF,
    ];
    for (i, &b) in scb.iter().enumerate() {
        mem.write_dram(0x0400 + i as u16, b);
    }

    suzy.write_reg(0xFC90, 0x01); // SUZYBUSEN
    assert!(suzy.write_reg(0xFC91, 0x01)); // SPRGO
    let ticks = suzy.run_sprite_engine(&mut mem, &mut disp, false);
    assert!(
        ticks >= 218,
        "SCB + 3 non-transparent pixels should charge ticks"
    );
    assert_eq!(suzy.sprites_drawn, 1);
    assert_eq!(
        disp.report.front_buffer_tear_writes, 0,
        "back-buffer blit must not tear"
    );

    // Verify pixels in back buffer ($E000):
    // (x=2,y=1) is byte $E000 + 80 + 1 = $E051: left pixel was 0 (transparent -> kept 0x5), right = 3 -> 0x53.
    assert_eq!(mem.read_dram(0xE051), 0x53);
    // (x=2,y=2) is byte $E000 + 160 + 1 = $E0A1: left=4, right=5 -> 0x45.
    assert_eq!(mem.read_dram(0xE0A1), 0x45);

    // Writing to Suzy while busy must be rejected and counted as a hardware fault!
    assert!(suzy.is_busy());
    suzy.write_reg(0xFC08, 0xAA);
    assert_eq!(suzy.busy_write_faults, 1);
    assert_eq!(suzy.vidbas, 0xE000, "busy write must be dropped");
}
