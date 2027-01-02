//! Tests 93C46 EEPROM through `LynxMachine` using the exact cc65 `libsrc/lynx/eeprom46.s` protocol:
//! CS = cartridge A7 (`offset & 0x80`), CLK = cartridge A1 (`offset & 0x02`),
//! DI/DO = `AUDIN` (`IODAT` bit 4), counter cleared by `SYSCTL1` strobe bit 0 and advanced by `RCART0`.

use build_lynx::emu::{io::Eeprom93C46, machine::LynxMachine, memory::DirtyPattern};

fn emit_sta(p: &mut Vec<u8>, val: u8, addr: u16) {
    p.extend_from_slice(&[0xA9, val, 0x8D, addr as u8, (addr >> 8) as u8]);
}

/// Emits `EE_SET_CS_LOW` (`SYSCTL1 = 3; SYSCTL1 = 2`) followed by `EE_SET_CS_HIGH` (128 `STZ RCART0`).
fn emit_cs_reset_then_high(p: &mut Vec<u8>) {
    emit_sta(p, 0x03, 0xFD87);
    emit_sta(p, 0x02, 0xFD87);
    // LDX #63; loop: STZ $FCB2; STZ $FCB2; DEX; BPL loop (128 writes -> offset = 128 -> A7 = 1)
    p.extend_from_slice(&[
        0xA2, 0x3F, 0x9C, 0xB2, 0xFC, 0x9C, 0xB2, 0xFC, 0xCA, 0x10, 0xF7,
    ]);
}

/// Emits `bits` MSB-first on AUDIN (`IODAT` bit 4), clocking A1 via 2+2 `STZ $FCB2` writes per bit.
fn emit_send_bits(p: &mut Vec<u8>, val: u32, bits: u8) {
    emit_sta(p, 0x1A, 0xFD8A); // IODIR: AUDIN output
    for i in (0..bits).rev() {
        let di = if ((val >> i) & 1) != 0 { 0x10 } else { 0x00 };
        emit_sta(p, 0x0B | di, 0xFD8B);
        // CLK = 1 (A1 goes 0 -> 1), then CLK = 0 (A1 goes 1 -> 0)
        p.extend_from_slice(&[
            0x9C, 0xB2, 0xFC, 0x9C, 0xB2, 0xFC, 0x9C, 0xB2, 0xFC, 0x9C, 0xB2, 0xFC,
        ]);
    }
}

#[test]
fn cc65_eeprom46_protocol_writes_and_reads_across_power_cycle() {
    // 1. Boot Lynx with erased 93C46, run 65SC02 cc65 protocol: EWEN, WRITE addr 5 = 0xCAFE, EWDS.
    let mut write_prog = Vec::new();
    emit_cs_reset_then_high(&mut write_prog);
    emit_send_bits(&mut write_prog, 0b1_0011_0000, 9); // EWEN
    emit_cs_reset_then_high(&mut write_prog);
    emit_send_bits(&mut write_prog, (0b1_0100_0101_u32 << 16) | 0xCAFE, 25); // WRITE addr 5
    emit_sta(&mut write_prog, 0x03, 0xFD87); // CS low
    emit_sta(&mut write_prog, 0x02, 0xFD87);
    emit_cs_reset_then_high(&mut write_prog);
    emit_send_bits(&mut write_prog, 0b1_0000_0000, 9); // EWDS
    emit_sta(&mut write_prog, 0x03, 0xFD87);
    emit_sta(&mut write_prog, 0x02, 0xFD87);
    write_prog.extend_from_slice(&[0x80, 0xFE]); // BRA -2

    let mut lynx1 = LynxMachine::new(DirtyPattern::AllFf);
    lynx1.mikey.configure_60hz();
    lynx1.cpu.pc = 0x0400;
    for (i, &b) in write_prog.iter().enumerate() {
        lynx1.mem.write_dram(0x0400 + i as u16, b);
    }
    for _ in 0..2_000 {
        lynx1.step();
    }
    assert_eq!(lynx1.eeprom.read_word(5), 0xCAFE);

    // 2. Power-cycle keeping only EEPROM, run cc65 EE_Send9Bit(READ 5) + EE_Read16Bit into $20:$21.
    let saved_eeprom: Eeprom93C46 = lynx1.eeprom;
    let mut read_prog = Vec::new();
    emit_cs_reset_then_high(&mut read_prog);
    emit_send_bits(&mut read_prog, 0b1_1000_0101, 9); // READ addr 5
    emit_sta(&mut read_prog, 0x0A, 0xFD8A); // IODIR: AUDIN input
    // EE_Read16Bit loop: 16 bits, 4x STZ $FCB2 per bit, sample IODAT bit 4 -> ROL $21; ROL $20.
    read_prog.extend_from_slice(&[
        0xA2, 0x10, 0x64, 0x20, 0x64, 0x21, // LDX #16; STZ $20; STZ $21
        0x9C, 0xB2, 0xFC, 0x9C, 0xB2, 0xFC, // CLK = 1
        0x9C, 0xB2, 0xFC, 0x9C, 0xB2, 0xFC, // CLK = 0
        0xAD, 0x8B, 0xFD, // LDA IODAT
        0x29, 0x10, // AND #$10
        0xC9, 0x10, // CMP #$10 (C = bit 4)
        0x26, 0x21, // ROL $21 (lo)
        0x26, 0x20, // ROL $20 (hi)
        0xCA, // DEX
        0xD0, 0xE6, // BNE -26
        0x80, 0xFE, // BRA -2
    ]);

    let mut lynx2 = LynxMachine::with_eeprom(DirtyPattern::All55, saved_eeprom);
    lynx2.mikey.configure_60hz();
    lynx2.cpu.pc = 0x0400;
    for (i, &b) in read_prog.iter().enumerate() {
        lynx2.mem.write_dram(0x0400 + i as u16, b);
    }
    for _ in 0..2_000 {
        lynx2.step();
    }
    let got = u16::from_be_bytes([lynx2.mem.read_dram(0x20), lynx2.mem.read_dram(0x21)]);
    assert_eq!(got, 0xCAFE);
}
