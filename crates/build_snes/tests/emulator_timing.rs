//! The test emulator keeps the time of a console: what an instruction costs, when VBlank comes, what the PPU ignores,
//! where `BRK` goes, and what is in memory after power-on.

use build_snes::emulator::{LINE_CLOCKS, REFRESH_CLOCKS, SnesEmulator, Transfers};

/// A 32 KiB cartridge that runs `program` from `$00:8000`, `nmi` from `$00:9000` and `brk` from `$00:A000`.
fn cartridge(program: &[u8], nmi: &[u8], brk: &[u8]) -> Vec<u8> {
    let mut rom = vec![0xEA; 0x8000];
    for (at, code) in [(0, program), (0x1000, nmi), (0x2000, brk)] {
        rom[at..at + code.len()].copy_from_slice(code);
    }
    for (vector, address) in [(0x7FFC, 0x8000u16), (0x7FEA, 0x9000), (0x7FE6, 0xA000)] {
        rom[vector..vector + 2].copy_from_slice(&address.to_le_bytes());
    }
    rom
}

/// `CLC; XCE; REP #$30`, which every program starts with.
const NATIVE: [u8; 4] = [0x18, 0xFB, 0xC2, 0x30];
const RTI: [u8; 1] = [0x40];

fn program(rest: &[u8]) -> Vec<u8> {
    [&NATIVE[..], rest].concat()
}

/// The clocks that `code` takes, which has to stay in the first scanline, before the pause for work RAM.
fn clocks_of(code: &[u8]) -> u64 {
    let run = |code: &[u8]| {
        let wait = program(&[code, &[0xCB]].concat());
        let mut emu = SnesEmulator::new(cartridge(&wait, &RTI, &RTI));
        emu.boot().unwrap().clocks
    };
    run(code) - run(&[])
}

#[test]
fn an_instruction_takes_the_time_of_its_memory_and_its_cycles() {
    // Slow ROM and work RAM take 8 clocks an access and a cycle without an access 6.
    assert_eq!(clocks_of(&[0xEA]), 8 + 6, "NOP");
    assert_eq!(clocks_of(&[0xA9, 0, 0]), 24, "LDA #");
    assert_eq!(clocks_of(&[0xA5, 0x10]), 16 + 16, "LDA dp");
    assert_eq!(clocks_of(&[0xBD, 0, 0x10]), 24 + 16 + 6, "LDA abs,X");
    assert_eq!(clocks_of(&[0xAF, 0, 0x10, 0x7E]), 32 + 16, "LDA long");
    assert_eq!(clocks_of(&[0xE6, 0x10]), 16 + 32 + 6, "INC dp");
    assert_eq!(
        clocks_of(&[0xAD, 0x14, 0x42]),
        24 + 12,
        "LDA of a fast register"
    );
    assert_eq!(clocks_of(&[0x80, 0]), 16 + 6, "BRA");
}

#[test]
fn the_clock_runs_through_the_dram_pause_and_block_moves() {
    // 1,000 bytes from $7E:1000 to $7E:2000, 7 cycles each, of which 2 use no memory.
    let code = [
        0xA9, 0xE7, 0x03, 0xA2, 0, 0x10, 0xA0, 0, 0x20, 0x54, 0x7E, 0x7E,
    ];
    let move_clocks = 1_000 * (5 * 8 + 2 * 6);
    let lines = move_clocks / LINE_CLOCKS;
    let clocks = clocks_of(&code);
    let expected = 9 * 8 + move_clocks + lines * 40;
    assert!(
        clocks.abs_diff(expected) <= 160,
        "{clocks} and not {expected}"
    );
}

#[test]
fn vblank_interrupts_a_program_that_never_waits() {
    // The main program enables the NMI and counts in $10 until the NMI has come three times ($12), then waits.
    let main = program(&[
        0x64, 0x10, 0x64, 0x12, 0xE2, 0x20, 0xA9, 0x80, 0x8D, 0x00, 0x42, 0xC2,
        0x20, // NMITIMEN
        0xE6, 0x10, 0xA5, 0x12, 0xC9, 3, 0, 0x90, 0xF7, 0xCB,
    ]);
    let nmi = [0x48, 0xE6, 0x12, 0xAF, 0x10, 0x42, 0x00, 0x68, 0x40];
    let mut emu = SnesEmulator::new(cartridge(&main, &nmi, &RTI));
    let ran = emu.boot().unwrap();
    assert_eq!(ran.refreshes, 3);
    let (first, last) = (225 * LINE_CLOCKS, 225 * LINE_CLOCKS + 2 * REFRESH_CLOCKS);
    assert!(
        (last..last + 2_000).contains(&ran.clocks),
        "{} {first}",
        ran.clocks
    );
    assert!(
        emu.wram()[0x10] != 0,
        "the main program went on between them"
    );
}

/// Writes the word `$1234` to VRAM `$0000` with the screen on (`inidisp`), at once or after an NMI.
fn vram_after(inidisp: u8, in_vblank: bool) -> (u16, Transfers) {
    let mut code = vec![0xE2, 0x20, 0xA9, inidisp, 0x8D, 0x00, 0x21];
    if in_vblank {
        code.extend([0xA9, 0x80, 0x8D, 0x00, 0x42, 0xCB]);
    }
    code.extend([0xA9, 0x80, 0x8D, 0x15, 0x21, 0xC2, 0x20, 0x9C, 0x16, 0x21]);
    code.extend([0xA9, 0x34, 0x12, 0x8D, 0x18, 0x21, 0xCB]);
    let mut emu = SnesEmulator::new(cartridge(&program(&code), &RTI, &RTI));
    for _ in 0..1 + usize::from(in_vblank) {
        emu.boot().unwrap();
    }
    (emu.ppu().vram_word(0), emu.take_transfers())
}

#[test]
fn the_ppu_ignores_what_comes_while_it_draws() {
    let (sent, dropped) = (
        |sent| Transfers { sent, dropped: 0 },
        |dropped| Transfers { sent: 0, dropped },
    );
    assert_eq!(vram_after(0x0F, false), (0, dropped(2)));
    assert_eq!(vram_after(0x0F, true), (0x1234, sent(2)));
    assert_eq!(
        vram_after(0x80, false),
        (0x1234, sent(0)),
        "the screen is off"
    );
}

#[test]
fn a_transfer_longer_than_vblank_loses_its_end() {
    // After an NMI, 16,384 bytes from ROM to VRAM through channel 0.
    let code = [
        0xE2, 0x20, 0xA9, 0x0F, 0x8D, 0x00, 0x21, 0xA9, 0x80, 0x8D, 0x00, 0x42, 0xCB, 0x8D, 0x15,
        0x21, 0xC2, 0x20, 0x9C, 0x16, 0x21, 0xA9, 0x01, 0x18, 0x8D, 0x00, 0x43, 0xA9, 0x00, 0x80,
        0x8D, 0x02, 0x43, 0xA9, 0x00, 0x40, 0x8D, 0x05, 0x43, 0xE2, 0x20, 0x9C, 0x04, 0x43, 0xA9,
        0x01, 0x8D, 0x0B, 0x42, 0xCB,
    ];
    let mut emu = SnesEmulator::new(cartridge(&program(&code), &RTI, &RTI));
    emu.boot().unwrap();
    let ran = emu.boot().unwrap();
    let Transfers { sent, dropped } = emu.take_transfers();
    assert_eq!(sent + dropped, 16_384);
    assert!((5_900..6_200).contains(&sent), "{sent} bytes arrived");
    assert!(ran.clocks > 16_384 * 8, "{} clocks", ran.clocks);
}

#[test]
fn brk_goes_to_its_vector() {
    // The handler writes $55 to $10 and stops the CPU.
    let brk = [0xA9, 0x55, 0x00, 0x85, 0x10, 0xDB];
    let mut emu = SnesEmulator::new(cartridge(&program(&[0x00, 0x00, 0xCB]), &RTI, &brk));
    let error = emu.boot().unwrap_err().to_string();
    assert!(error.contains("stopped itself"), "{error}");
    assert_eq!(emu.wram()[0x10], 0x55);
}

#[test]
fn memory_holds_anything_after_power_on_and_the_battery_keeps_its_part() {
    // Copies $7E:3000 to $70:0002.
    let code = program(&[0xAF, 0x00, 0x30, 0x7E, 0x8F, 0x02, 0x00, 0x70, 0xCB]);
    let rom = cartridge(&code, &RTI, &RTI);
    let mut first = SnesEmulator::power_on(rom.clone(), 0x5A, None);
    assert_eq!(first.ppu().vram_word(77), 0x5A5A);
    first.boot().unwrap();
    assert_eq!(first.sram()[..4], [0x5A; 4]);
    let mut second = SnesEmulator::power_on(rom, 0x33, Some(first.sram()));
    second.boot().unwrap();
    assert_eq!(second.sram()[..5], [0x5A, 0x5A, 0x33, 0x33, 0x5A]);
}
