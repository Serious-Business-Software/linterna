use sega8_hw::mapper::RamInit;
use sega8_hw::vdp::{CYCLES_PER_FRAME, CYCLES_PER_LINE, SCANLINES_PER_FRAME, SystemKind, Vdp};

#[test]
fn gamegear_12bit_cram_latch_and_sms_6bit_cram() {
    let mut gg = Vdp::new(SystemKind::GameGear, RamInit::Zero);
    // Set CRAM write mode at index 0 (code 3, addr 0x0000)
    gg.write_control(0x00);
    gg.write_control(0xC0);
    // Even byte latches low 8 bits (GGGG_RRRR = 0x5F), odd byte commits 12-bit word (0x0A5F -> R=15, G=5, B=10)
    gg.write_data(0x5F, 0);
    assert_eq!(gg.cram_rgb24(0), [0, 0, 0]);
    gg.write_data(0x0A, 16);
    assert_eq!(gg.cram_rgb24(0), [0xFF, 0x55, 0xAA]);

    let mut sms = Vdp::new(SystemKind::MasterSystem, RamInit::Zero);
    sms.write_control(0x00);
    sms.write_control(0xC0);
    // SMS 6-bit color: 00BBGGRR = 0b00_11_01_10 -> R=2 (0xAA), G=1 (0x55), B=3 (0xFF)
    sms.write_data(0b00_11_01_10, 0);
    assert_eq!(sms.cram_rgb24(0), [0xAA, 0x55, 0xFF]);
}

#[test]
fn active_display_drops_fast_vram_writes_while_vblank_accepts_them() {
    assert_eq!(CYCLES_PER_LINE, 228);
    assert_eq!(SCANLINES_PER_FRAME, 262);
    assert_eq!(CYCLES_PER_FRAME, 59_736);

    let mut vdp = Vdp::new(SystemKind::GameGear, RamInit::Zero);
    // Enable display (reg 1 bit 6 = 0x40) and VBlank IRQ (bit 5 = 0x20)
    vdp.write_control(0x60);
    vdp.write_control(0x81);
    // Set VRAM write at 0x0100 (code 1)
    vdp.write_control(0x00);
    vdp.write_control(0x41);

    // During active display (line 10): first write succeeds, second 16 T later is DROPPED (< 29 T)
    vdp.tick(10 * CYCLES_PER_LINE);
    vdp.write_data(0xAA, 10 * CYCLES_PER_LINE);
    vdp.write_data(0xBB, 10 * CYCLES_PER_LINE + 16);
    assert_eq!(vdp.vram()[0x0100], 0xAA);
    assert_eq!(vdp.vram()[0x0101], 0x00);
    assert_eq!(vdp.dropped_vram_writes(), 1);

    // Advance into VBlank (line 192): VBlank flag sets, IRQ asserted, rapid 16-T OUTI writes succeed
    vdp.tick((192 - 10) * CYCLES_PER_LINE);
    assert!(vdp.irq_pending());
    assert_ne!(vdp.read_status() & 0x80, 0);
    assert!(!vdp.irq_pending());

    let t0 = 192 * CYCLES_PER_LINE;
    vdp.write_control(0x00);
    vdp.write_control(0x42); // VRAM 0x0200
    vdp.write_data(0x11, t0);
    vdp.write_data(0x22, t0 + 16);
    vdp.write_data(0x33, t0 + 32);
    assert_eq!(&vdp.vram()[0x0200..0x0203], &[0x11, 0x22, 0x33]);
    assert_eq!(vdp.dropped_vram_writes(), 1);
}
