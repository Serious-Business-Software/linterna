use sega8_hw::mapper::RamInit;
use sega8_hw::vdp::{CYCLES_PER_FRAME, SystemKind, Vdp};

fn write_vram(vdp: &mut Vdp, addr: u16, bytes: &[u8]) {
    vdp.write_control((addr & 0xFF) as u8);
    vdp.write_control(((addr >> 8) & 0x3F) as u8 | 0x40);
    for (i, &b) in bytes.iter().enumerate() {
        vdp.write_data(b, i as u64 * 32);
    }
}

fn write_gg_cram(vdp: &mut Vdp, entry: u8, r4: u8, g4: u8, b4: u8) {
    let byte_addr = entry * 2;
    vdp.write_control(byte_addr);
    vdp.write_control(0xC0);
    vdp.write_data((r4 & 0x0F) | ((g4 & 0x0F) << 4), 0);
    vdp.write_data(b4 & 0x0F, 32);
}

#[test]
fn gamegear_160x144_viewport_crop_and_sprite_8_per_line_overflow() {
    let mut vdp = Vdp::new(SystemKind::GameGear, RamInit::Zero);
    // Configure registers with display blanked while uploading VRAM (as on real hardware)
    for (reg, val) in [(0, 0x04), (1, 0x00), (2, 0xFF), (5, 0xFF), (6, 0x00)] {
        vdp.write_control(val);
        vdp.write_control(0x80 | reg);
    }
    // Palette 0 entry 1 = pure green (0x00, 0xFF, 0x00); Palette 1 entry 1 = pure red (0xFF, 0x00, 0x00)
    write_gg_cram(&mut vdp, 1, 0, 15, 0);
    write_gg_cram(&mut vdp, 17, 15, 0, 0);

    // Tile 1: solid color index 1 (bitplane 0 = 0xFF, planes 1..3 = 0x00 for all 8 rows)
    let mut tile1 = [0u8; 32];
    for row in 0..8 {
        tile1[row * 4] = 0xFF;
    }
    write_vram(&mut vdp, 32, &tile1);

    // Place tile 1 at nametable (col=6, row=3) -> VDP pixel (48, 24) -> Game Gear LCD pixel (0, 0)!
    let nt_addr = 0x3800 + (3 * 32 + 6) * 2;
    write_vram(&mut vdp, nt_addr, &[0x01, 0x00]);

    // Place 9 sprites on VDP scanline 24 (y=23 -> displays on line 24..31):
    // First 8 sprites at X=0,8,16,24,32,40 (off-screen left!) and X=48,56 (visible!)
    // 9th sprite at X=64 (GG X=16) MUST be dropped by hardware 8-per-line limit!
    let mut sat_y = [0xD0u8; 64];
    let mut sat_xn = [0u8; 128];
    for i in 0..9usize {
        sat_y[i] = 23;
        sat_xn[i * 2] = (i * 8) as u8;
        sat_xn[i * 2 + 1] = 1;
    }
    write_vram(&mut vdp, 0x3F00, &sat_y);
    write_vram(&mut vdp, 0x3F80, &sat_xn);
    // Now turn display on (reg 1 bit 6 = 0x40) and tick through a full frame so Vdp::tick renders scanlines
    vdp.write_control(0x40);
    vdp.write_control(0x81);
    assert!(vdp.tick(CYCLES_PER_FRAME));

    let overflow_after_tick = vdp.sprite_overflow_count();
    assert!(overflow_after_tick >= 8);
    let (w, h, pixels) = vdp.render_frame();
    // Calling render_frame() again must not double-count sprite overflow!
    let _ = vdp.render_frame();
    assert_eq!(vdp.sprite_overflow_count(), overflow_after_tick);
    assert_eq!((w, h), (160, 144));
    assert_eq!(pixels.len(), 160 * 144);
    // Pixel (0, 0) has sprite 6 (X=48) in red on top of green tile 1
    assert_eq!(pixels[0], [0xFF, 0x00, 0x00]);
    // Pixel (8, 0) has sprite 7 (X=56) in red
    assert_eq!(pixels[8], [0xFF, 0x00, 0x00]);
    // Pixel (16, 0) had sprite 8 (9th sprite on line 24) -> dropped! Background is black (tile 0)
    assert_eq!(pixels[16], [0x00, 0x00, 0x00]);
}

#[test]
fn master_system_renders_full_256x192_canvas() {
    let mut sms = Vdp::new(SystemKind::MasterSystem, RamInit::Zero);
    for (reg, val) in [(0, 0x04), (1, 0x00), (2, 0xFF), (5, 0xFF)] {
        sms.write_control(val);
        sms.write_control(0x80 | reg);
    }
    // SMS backdrop palette 1 entry 0 = blue (0b00_11_00_00)
    sms.write_control(16);
    sms.write_control(0xC0);
    sms.write_data(0b00_11_00_00, 0);
    write_vram(&mut sms, 0x3F00, &[0xD0]); // no sprites
    sms.write_control(0x40);
    sms.write_control(0x81);
    assert!(sms.tick(CYCLES_PER_FRAME));
    let (w, h, pixels) = sms.render_frame();
    assert_eq!((w, h), (256, 192));
    assert_eq!(pixels.len(), 256 * 192);
    assert_eq!(pixels[0], [0x00, 0x00, 0x00]);
}
