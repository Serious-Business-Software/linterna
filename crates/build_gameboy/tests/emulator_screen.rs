//! The test emulator loses what a console would lose: writes to video memory while a line is drawn, and time.

use build_gameboy::emu::{GameboyEmulator, T_CYCLES_PER_FRAME};
use build_gameboy::header::{CgbMode, HeaderSpec, stamp_cartridge_header};
use build_gameboy::sm83_asm::{Cond, Reg8, Sm83Asm};

fn cartridge(program: impl FnOnce(&mut Sm83Asm)) -> GameboyEmulator {
    let mut asm = Sm83Asm::new(0);
    asm.pad_to(0x0150);
    program(&mut asm);
    let mut rom = asm.finish().unwrap();
    rom.resize(0x8000, 0);
    let header = HeaderSpec {
        title: "SCREEN",
        cgb: CgbMode::DmgOnly,
        version: 0,
    };
    stamp_cartridge_header(&mut rom, &header).unwrap();
    GameboyEmulator::from_rom(rom).unwrap()
}

/// Waits until `LY` is `line`.
fn wait_for_line(asm: &mut Sm83Asm, line: u8) {
    let again = asm.label();
    asm.bind(again);
    asm.ldh_a_imm8(0x44);
    asm.cp_a_imm8(line);
    asm.jr_cc(Cond::NZ, again);
}

/// Waits until the low bits of `STAT` are `mode`.
fn wait_for_mode(asm: &mut Sm83Asm, mode: u8) {
    let again = asm.label();
    asm.bind(again);
    asm.ldh_a_imm8(0x41);
    asm.and_a_imm8(3);
    asm.cp_a_imm8(mode);
    asm.jr_cc(Cond::NZ, again);
}

fn write(asm: &mut Sm83Asm, addr: u16, value: u8) {
    asm.ld_a_imm8(value);
    asm.ld_mem16_a(addr);
}

fn spin(asm: &mut Sm83Asm) {
    let here = asm.label();
    asm.bind(here);
    asm.jr(here);
}

#[test]
fn video_memory_takes_writes_in_vblank_and_between_lines_but_not_while_a_line_is_drawn() {
    let mut emu = cartridge(|asm| {
        wait_for_line(asm, 20);
        wait_for_mode(asm, 3);
        write(asm, 0x9800, 0x11);
        write(asm, 0xFE00, 0x11);
        wait_for_mode(asm, 0);
        write(asm, 0x9801, 0x22);
        wait_for_line(asm, 144);
        write(asm, 0x9802, 0x33);
        write(asm, 0xFE02, 0x33);
        spin(asm);
    });
    emu.run_frames(2).unwrap();
    assert_eq!(emu.vram_byte(0x1800), 0, "the PPU was reading this");
    assert_eq!(emu.oam_byte(0), 0, "the PPU was reading this");
    assert_eq!(emu.vram_byte(0x1801), 0x22);
    assert_eq!(emu.vram_byte(0x1802), 0x33);
    assert_eq!(emu.oam_byte(2), 0x33);
    assert_eq!(emu.lost_video_writes(), 2);
    assert_eq!(emu.vram_writes_outside_vblank(), 2);
}

#[test]
fn video_memory_reads_as_ff_while_a_line_is_drawn() {
    let mut emu = cartridge(|asm| {
        wait_for_line(asm, 20);
        wait_for_mode(asm, 3);
        asm.ld_a_mem16(0x9800);
        asm.ld_mem16_a(0xC000);
        spin(asm);
    });
    emu.run_frames(1).unwrap();
    assert_eq!(emu.read_wram(0), 0xFF);
}

#[test]
fn switching_the_screen_off_while_it_draws_is_an_error() {
    let mut emu = cartridge(|asm| {
        wait_for_line(asm, 20);
        asm.xor_a_r(Reg8::A);
        asm.ldh_imm8_a(0x40);
        spin(asm);
    });
    let error = emu.run_frames(1).unwrap_err().to_string();
    assert!(error.contains("outside VBlank"), "{error}");
}

/// A game loop that marks a pass and then waits for three pictures.
fn every_third_picture(asm: &mut Sm83Asm) {
    let frame = asm.label();
    asm.bind(frame);
    asm.ld_r_r(Reg8::B, Reg8::B);
    for _ in 0..3 {
        wait_for_line(asm, 0);
        wait_for_line(asm, 144);
    }
    asm.jp_label(frame);
}

#[test]
fn game_frames_are_timed_in_pictures_of_the_screen() {
    let mut emu = cartridge(every_third_picture);
    emu.run_game_frames(1, 1).unwrap();
    let cycles = emu.run_game_frames(4, 13).unwrap();
    let pictures = cycles / u64::from(T_CYCLES_PER_FRAME);
    assert!((11..=12).contains(&pictures), "{pictures}");

    let error = emu.run_game_frames(4, 4).unwrap_err().to_string();
    assert!(error.contains("longer than 4 LCD frames"), "{error}");
}
