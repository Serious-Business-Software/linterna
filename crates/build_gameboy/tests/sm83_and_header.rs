//! Cartridge header checksums, Sharp SM83 assembler, and MBC5 + DMG PPU/Joypad/VBlank emulator tests.

use build_gameboy::emu::GameboyEmulator;
use build_gameboy::header::{
    CgbMode, HeaderSpec, NINTENDO_LOGO, stamp_cartridge_header, verify_header,
};
use build_gameboy::sm83_asm::{Cond, Reg8, Reg16, Sm83Asm};
use gameboy::{PaletteKind, keys};

#[test]
fn cartridge_header_writes_exact_nintendo_logo_title_mbc5_and_boot_rom_checksums() {
    let mut rom = vec![0xFFu8; 64 * 1024];
    rom[0x0150] = 0x76; // HALT
    let spec = HeaderSpec {
        title: "Pocket Coin!",
        cgb: CgbMode::Compatible,
        version: 3,
    };
    stamp_cartridge_header(&mut rom, &spec).unwrap();

    assert_eq!(&rom[0x0100..0x0104], &[0x00, 0xC3, 0x50, 0x01]);
    assert_eq!(&rom[0x0104..0x0134], &NINTENDO_LOGO);
    assert_eq!(&rom[0x0134..0x0141], b"POCKET COIN!\0");
    assert_eq!(rom[0x0143], 0x80);
    assert_eq!(rom[0x0147], 0x1B); // MBC5+RAM+BATTERY
    assert_eq!(rom[0x0148], 0x01); // 64 KB = 4 banks
    assert_eq!(rom[0x0149], 0x04); // 128 KB SRAM = 16 banks
    assert_eq!(rom[0x014C], 3);
    verify_header(&rom).expect("valid DMG boot ROM header and global checksums");

    // Flipping one header byte invalidates the DMG boot ROM header checksum.
    rom[0x0134] ^= 0x01;
    assert!(verify_header(&rom).is_err());
}

#[test]
fn sm83_emulator_runs_mbc5_banking_joypad_vblank_interrupt_oam_dma_and_dmg_ppu() {
    let mut bank0 = Sm83Asm::new(0x0000);
    // Pad up to VBlank vector 0x0040
    bank0.pad_to(0x0040);
    // VBlank ISR at 0x0040: increment frame counter at 0xC0A0, trigger OAM DMA from 0xC000, RETI
    bank0.ld_hl_imm16(0xC0A0);
    bank0.inc_ind_hl();
    bank0.ld_a_imm8(0xC0);
    bank0.ldh_imm8_a(0x46); // OAM DMA transfer 0xC000..0xC09F -> 0xFE00..0xFE9F
    bank0.reti();

    bank0.pad_to(0x0150);
    // Boot entry at 0x0150:
    bank0.di();
    bank0.ld_rr_imm16(Reg16::SP, 0xE000);
    // Enable MBC5 external RAM (0x0A -> 0x0000)
    bank0.ld_a_imm8(0x0A);
    bank0.ld_mem16_a(0x0000);
    // Select RAM bank 2 and write 0x5A to 0xA123, then switch to RAM bank 0 and verify isolation
    bank0.ld_a_imm8(0x02);
    bank0.ld_mem16_a(0x4000);
    bank0.ld_a_imm8(0x5A);
    bank0.ld_mem16_a(0xA123);
    bank0.xor_a_r(Reg8::A);
    bank0.ld_mem16_a(0x4000);

    // Switch MBC5 ROM bank to bank 2 (0x2000 = 2) and call helper at 0x4000
    bank0.ld_a_imm8(0x02);
    bank0.ld_mem16_a(0x2000);
    bank0.call_imm16(0x4000);

    // Wait for VBlank, where a console allows the LCD to stop
    let wait_vblank = bank0.label();
    bank0.bind(wait_vblank);
    bank0.ldh_a_imm8(0x44);
    bank0.cp_a_imm8(144);
    bank0.jr_cc(Cond::NZ, wait_vblank);

    // Turn LCD off briefly (`LCDC = 0`), upload solid sprite tile #4 into VRAM 0x8040 (all 0xFF/0x00 -> color idx 1)
    bank0.xor_a_r(Reg8::A);
    bank0.ldh_imm8_a(0x40);
    bank0.ld_rr_imm16(Reg16::HL, 0x8040);
    bank0.ld_r_imm8(Reg8::B, 8);
    let tile_loop = bank0.label();
    bank0.bind(tile_loop);
    bank0.ld_a_imm8(0xFF);
    bank0.ld_hli_a();
    bank0.xor_a_r(Reg8::A);
    bank0.ld_hli_a();
    bank0.dec_r(Reg8::B);
    bank0.jr_cc(Cond::NZ, tile_loop);

    // Set BGP = 0x1B (inverted DMG palette: BG color 0 -> darkest 3!), OBP0 = 0xE0 (sprite color 1 -> lightest 0!)
    bank0.ld_a_imm8(0x1B);
    bank0.ldh_imm8_a(0x47);
    bank0.ld_a_imm8(0xE0);
    bank0.ldh_imm8_a(0x48);

    // Place sprite 0 in WRAM DMA shadow 0xC000: Y = 72+16 = 88, X = 80+8 = 88, tile = 4, flags = 0
    bank0.ld_a_imm8(88);
    bank0.ld_mem16_a(0xC000);
    bank0.ld_mem16_a(0xC001);
    bank0.ld_a_imm8(4);
    bank0.ld_mem16_a(0xC002);
    bank0.xor_a_r(Reg8::A);
    bank0.ld_mem16_a(0xC003);

    // Turn LCD on (LCDC = 0x93), enable VBlank interrupt (IE = 0x01), EI
    bank0.ld_a_imm8(0x93);
    bank0.ldh_imm8_a(0x40);
    bank0.ld_a_imm8(0x01);
    bank0.ldh_imm8_a(0xFF);
    bank0.ei();

    // Main loop: HALT for VBlank, read joypad D-pad (`P1 = 0x20`), if RIGHT (bit 0 low) increment sprite X at 0xC001
    let main_loop = bank0.label();
    bank0.bind(main_loop);
    bank0.halt();
    bank0.ld_a_imm8(0x20); // select D-pad (P14 = 0, P15 = 1)
    bank0.ldh_imm8_a(0x00);
    bank0.ldh_a_imm8(0x00);
    bank0.bit_u3_r(0, Reg8::A); // bit 0 == 0 when RIGHT pressed
    let no_right = bank0.label();
    bank0.jr_cc(Cond::NZ, no_right);
    bank0.ld_hl_imm16(0xC001);
    bank0.inc_ind_hl();
    bank0.bind(no_right);
    bank0.jp_label(main_loop);

    let mut bank0_bytes = bank0.finish().unwrap();
    bank0_bytes.resize(0x4000, 0x00);

    // Bank 1 (unused filler) and Bank 2 (writes 0x77 to 0xC0B0 and returns)
    let bank1_bytes = vec![0x00u8; 0x4000];
    let mut bank2 = Sm83Asm::new(0x4000);
    bank2.ld_a_imm8(0x77);
    bank2.ld_mem16_a(0xC0B0);
    bank2.ret();
    let mut bank2_bytes = bank2.finish().unwrap();
    bank2_bytes.resize(0x4000, 0x00);
    let bank3_bytes = vec![0x00u8; 0x4000];

    let mut rom = Vec::with_capacity(0x10000);
    rom.extend_from_slice(&bank0_bytes);
    rom.extend_from_slice(&bank1_bytes);
    rom.extend_from_slice(&bank2_bytes);
    rom.extend_from_slice(&bank3_bytes);
    stamp_cartridge_header(
        &mut rom,
        &HeaderSpec {
            title: "SM83 TEST",
            cgb: CgbMode::Compatible,
            version: 1,
        },
    )
    .unwrap();

    let mut emu = GameboyEmulator::from_rom(rom).unwrap();
    emu.set_buttons(keys::RIGHT);
    emu.run_frames(4).unwrap();

    // Bank 2 code ran and wrote 0x77 to WRAM 0xC0B0
    assert_eq!(emu.read_wram(0x00B0), 0x77);
    // MBC5 RAM bank 2 retained 0x5A while RAM bank 0 remained 0x00
    assert_eq!(emu.read_sram(2, 0x0123), 0x5A);
    assert_eq!(emu.read_sram(0, 0x0123), 0x00);
    // VBlank ISR ran across frames, moved sprite X rightwards, and DMA'd it into hardware OAM 0xFE00!
    assert!(emu.read_wram(0x00A0) >= 3);
    assert!(emu.oam_byte(1) > 88);

    // Rendered 160x144 LCD frame has lightest pixel at sprite's new X, darkest pixel in corner!
    let rgba = emu.render_rgba(PaletteKind::DmgGreen);
    let sprite_screen_x = usize::from(emu.oam_byte(1) - 8);
    let sprite_px = &rgba[(72 * 160 + sprite_screen_x) * 4..(72 * 160 + sprite_screen_x) * 4 + 4];
    let corner_px = &rgba[0..4];
    assert_ne!(sprite_px, corner_px);
    assert!(sprite_px[1] > corner_px[1]);
}
