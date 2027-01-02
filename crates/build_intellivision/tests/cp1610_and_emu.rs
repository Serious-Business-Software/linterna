//! CP1610 instruction encoder and CP1610 + STIC + PSG hardware emulator tests.

use build_intellivision::cp1610::{Assembler, Cond, Reg, ShiftReg};
use build_intellivision::emu::Emulator;
use build_intellivision::rom::{RomImage, RomSegment};

#[test]
fn cp1610_encoder_and_cpu_execute_alu_shifts_stack_subroutines_and_branches() {
    let mut asm = Assembler::new(0x5000);
    // EXEC header at $5000..$500E pointing $5002 and $500D to `_start`.
    for i in 0..16 {
        if i == 2 || i == 13 {
            asm.emit_label_addr("_start");
        } else {
            asm.emit_raw(0x0000);
        }
    }

    asm.label("_start");
    asm.mvii(0x02F1, Reg::R6);
    asm.mvii(0x1234, Reg::R0);
    asm.swap(ShiftReg::R0, false); // R0 = 0x3412
    asm.mvii(0x0006, Reg::R1);
    asm.addr(Reg::R1, Reg::R0); // R0 = 0x3418
    asm.pshr(Reg::R0);
    asm.mvii(0, Reg::R0);
    asm.pulr(Reg::R2); // R2 = 0x3418
    asm.jsr(Reg::R5, "double_r2");
    // Store result to Cartridge RAM $8100 and halt.
    asm.mvo_direct(Reg::R2, 0x8100);
    // Test loop + conditional branch: sum 1..=5 into R3 -> 15 -> store at $8101.
    asm.mvii(5, Reg::R1);
    asm.mvii(0, Reg::R3);
    asm.label("sum_loop");
    asm.addr(Reg::R1, Reg::R3);
    asm.decr(Reg::R1);
    asm.branch(Cond::Bneq, "sum_loop");
    asm.mvo_direct(Reg::R3, 0x8101);
    asm.hlt();

    asm.label("double_r2");
    asm.sll(ShiftReg::R2, false);
    asm.jr(Reg::R5);

    let words = asm.finish().unwrap();
    let rom = RomImage::from_segments(
        vec![RomSegment {
            start_addr: 0x5000,
            words,
        }],
        &[(0x8100, 0x9EFF)],
    )
    .unwrap();
    let encoded = rom.encode_icart();
    let mut emu = Emulator::from_rom_bytes(&encoded).unwrap();
    emu.run_cycles(2_000);
    assert!(emu.cpu().halted);
    assert_eq!(emu.read_word(0x8100), 0x6830);
    assert_eq!(emu.read_word(0x8101), 15);
}

#[test]
fn stic_enforces_vblank_only_register_and_gram_access_and_display_handshake() {
    let mut asm = Assembler::new(0x5000);
    for i in 0..16 {
        if i == 2 || i == 13 {
            asm.emit_label_addr("_start");
        } else {
            asm.emit_raw(0x0000);
        }
    }

    asm.label("_start");
    asm.mvii(0x02F1, Reg::R6);
    // Attempt illegal STIC MOB X write ($0000) and GRAM write ($3800) OUTSIDE VBlank: STIC must ignore both!
    asm.mvii(0x0228, Reg::R0);
    asm.mvo_direct(Reg::R0, 0x0000);
    asm.mvii(0x00FF, Reg::R0);
    asm.mvo_direct(Reg::R0, 0x3800);

    // Install VBlank ISR into $0100 (low byte) and $0101 (high byte).
    asm.mvii_label("vblank_isr", Reg::R0);
    asm.mvo_direct(Reg::R0, 0x0100);
    asm.swap(ShiftReg::R0, false);
    asm.mvo_direct(Reg::R0, 0x0101);
    asm.eis();

    asm.label("spin");
    asm.branch(Cond::B, "spin");

    asm.label("vblank_isr");
    // Write STIC handshake $0020, read $0021 for Color Stack mode, write MOB 0 and GRAM card 0!
    asm.mvii(1, Reg::R0);
    asm.mvo_direct(Reg::R0, 0x0020);
    asm.mvi_direct(0x0021, Reg::R0);
    asm.mvii(0x0230, Reg::R0); // VISB + X=48 (screen_x = 40)
    asm.mvo_direct(Reg::R0, 0x0000);
    asm.mvii(0x0128, Reg::R0); // YSIZE2 + Y=40 (screen_y = 32)
    asm.mvo_direct(Reg::R0, 0x0008);
    asm.mvii(0x0806, Reg::R0); // GRAM card 0, Yellow (6)
    asm.mvo_direct(Reg::R0, 0x0010);
    asm.mvii(0x00FF, Reg::R0);
    asm.mvo_direct(Reg::R0, 0x3800);
    // Write PSG Channel A tone period $00A0 and volume 12.
    asm.mvii(0x00A0, Reg::R0);
    asm.mvo_direct(Reg::R0, 0x01F0);
    asm.mvii(0x003E, Reg::R0); // Enable Tone A (bit 0 = 0)
    asm.mvo_direct(Reg::R0, 0x01F8);
    asm.mvii(12, Reg::R0);
    asm.mvo_direct(Reg::R0, 0x01FB);

    // Return from EXEC interrupt frame (pop R4..R1, status->RSWD, R0, R5, EIS, PC).
    asm.pulr(Reg::R4);
    asm.pulr(Reg::R3);
    asm.pulr(Reg::R2);
    asm.pulr(Reg::R1);
    asm.pulr(Reg::R0);
    asm.rswd(Reg::R0);
    asm.pulr(Reg::R0);
    asm.pulr(Reg::R5);
    asm.eis();
    asm.pulr(Reg::R7);

    let words = asm.finish().unwrap();
    let rom = RomImage::from_segments(
        vec![RomSegment {
            start_addr: 0x5000,
            words,
        }],
        &[],
    )
    .unwrap();
    let mut emu = Emulator::from_rom_bytes(&rom.encode_icart()).unwrap();

    // Run 500 cycles in active display (before first VBlank): illegal writes must NOT have landed!
    emu.run_cycles(500);
    assert_eq!(emu.stic_reg(0x0000), 0);
    assert_eq!(emu.gram_byte(0), 0);

    // Run a complete frame (delivering VBlank): ISR runs during VBlank and populates STIC, GRAM, and PSG!
    emu.step_frame();
    assert!(emu.display_enabled());
    assert_eq!(emu.stic_reg(0x0000), 0x0230);
    assert_eq!(emu.gram_byte(0), 0xFF);
    assert_eq!(emu.psg().channel_period(0), 0x00A0);
    assert_eq!(emu.psg().channel_volume(0), 12);
    assert!(emu.psg().tone_enabled(0));
}
