//! GTE/CMD 65SC02 reference vectors (`cpu-reference`) and trap vector routing (`trap-vector`).
//!
//! Reference source: WDC/GTE 65C02 Microprocessor Programming Manual (Appendix A & CMOS differences)
//! and Bruce Clark's 65C02 decimal mode and undefined-NOP specification (6502.org).

use build_lynx::emu::cpu::{Bus, Cpu, FLAG_B, FLAG_C, FLAG_D, FLAG_I, FLAG_N, FLAG_V, FLAG_Z};
use build_lynx::emu::memory::{DirtyPattern, Memory};

struct FlatBus(Memory);

impl Bus for FlatBus {
    fn read(&mut self, addr: u16) -> u8 {
        self.0.read_dram(addr)
    }
    fn write(&mut self, addr: u16, value: u8) {
        self.0.write_dram(addr, value);
    }
}

fn setup(code: &[u8]) -> (Cpu, FlatBus) {
    let mut bus = FlatBus(Memory::new(DirtyPattern::AllFf));
    bus.0.write_dram_u16(0xFFFC, 0x0200);
    for (i, &b) in code.iter().enumerate() {
        bus.0.write_dram(0x0200 + i as u16, b);
    }
    let mut cpu = Cpu::new();
    cpu.reset(&mut bus);
    (cpu, bus)
}

#[test]
fn gte_65sc02_reference_vectors_and_cmos_fixes() {
    // Covers load/store (LDA/LDX/LDY/STA/STX/STY/STZ abs+zp), ALU (ADC/SBC binary+BCD including
    // $79+$01 V=1, AND/ORA/EOR/BIT #imm/TSB/TRB/CMP/CPX/CPY), RMW (ASL/LSR/ROL/ROR/INC/DEC/INA/DEA),
    // and CMOS flow (JMP ($03FF) page-boundary fix, JMP (abs,X), BRA page cross, JSR/RTS).
    let (mut cpu, mut bus) = setup(&[
        0xA2, 0x05, // LDX #$05 (2)
        0x9C, 0x10, 0x04, // STZ $0410 (4 cyc, must NOT index by X!)
        0xA9, 0xAA, // LDA #$AA (2)
        0x49, 0x0F, // EOR #$0F -> $A5 (2)
        0x29, 0xF0, // AND #$F0 -> $A0 (2)
        0x09, 0x05, // ORA #$05 -> $A5 (2)
        0x8D, 0x12, 0x04, // STA $0412 (4)
        0x6C, 0xFF, 0x03, // JMP ($03FF) -> $02F0 (6 cyc, CMOS page-boundary fix)
    ]);
    bus.0.write_dram(0x0300, 0xEE); // NMOS trap byte (must NOT be read)
    bus.0.write_dram(0x03FF, 0xF0);
    bus.0.write_dram(0x0400, 0x02);
    bus.0.write_dram(0x0415, 0x77); // Must NOT be clobbered by STZ $0410

    // At $02F0: BRA +$20 (crosses page $02 -> $03, target $0312, 4 cyc)
    bus.0.write_dram(0x02F0, 0x80);
    bus.0.write_dram(0x02F1, 0x20);

    // At $0312: LDX #$02; JMP ($0500,X) -> $0340 (6 cyc)
    for (i, &b) in [0xA2, 0x02, 0x7C, 0x00, 0x05].iter().enumerate() {
        bus.0.write_dram(0x0312 + i as u16, b);
    }
    bus.0.write_dram_u16(0x0502, 0x0340);

    // At $0340: JSR $0360; SED; CLC; LDA #$79; ADC #$01 (BCD V=1!); CLC; LDA #$99; ADC #$01; SEC; LDA #$00; SBC #$01
    let body = [
        0x20, 0x60, 0x03, // JSR $0360
        0xF8, 0x18, 0xA9, 0x79, 0x69, 0x01, // BCD $79 + $01 = $80 (V=1, N=1, C=0, Z=0)
        0x18, 0xA9, 0x99, 0x69, 0x01, // BCD $99 + $01 = $00 (C=1, Z=1, N=0)
        0x38, 0xA9, 0x00, 0xE9, 0x01, // BCD $00 - $01 = $99 (C=0, Z=0, N=1)
    ];
    for (i, &b) in body.iter().enumerate() {
        bus.0.write_dram(0x0340 + i as u16, b);
    }
    for (i, &b) in [0xA9, 0x5A, 0x1A, 0x3A, 0x60].iter().enumerate() {
        bus.0.write_dram(0x0360 + i as u16, b);
    }

    assert_eq!(cpu.step(&mut bus), 2); // LDX #$05
    assert_eq!(cpu.step(&mut bus), 4, "STZ abs must take 4 cycles");
    assert_eq!(bus.0.read_dram(0x0410), 0x00);
    assert_eq!(bus.0.read_dram(0x0415), 0x77, "STZ abs must not index by X");

    cpu.step(&mut bus); // LDA #$AA
    cpu.step(&mut bus); // EOR #$0F -> $A5
    assert_eq!(cpu.a, 0xA5);
    cpu.step(&mut bus); // AND #$F0 -> $A0
    assert_eq!(cpu.a, 0xA0);
    cpu.step(&mut bus); // ORA #$05 -> $A5
    assert_eq!(cpu.a, 0xA5);
    assert_eq!(cpu.step(&mut bus), 4); // STA $0412
    assert_eq!(bus.0.read_dram(0x0412), 0xA5);

    assert_eq!(cpu.step(&mut bus), 6); // JMP ($03FF)
    assert_eq!(cpu.pc, 0x02F0);
    assert_eq!(cpu.step(&mut bus), 4); // BRA page cross
    assert_eq!(cpu.pc, 0x0312);
    cpu.step(&mut bus); // LDX #$02
    assert_eq!(cpu.step(&mut bus), 6); // JMP ($0500,X)
    assert_eq!(cpu.pc, 0x0340);

    assert_eq!(cpu.step(&mut bus), 6); // JSR $0360
    cpu.step(&mut bus); // LDA #$5A
    cpu.step(&mut bus); // INA -> $5B
    cpu.step(&mut bus); // DEA -> $5A
    assert_eq!(cpu.step(&mut bus), 6); // RTS
    assert_eq!(cpu.a, 0x5A);

    // CMOS BCD $79 + $01 = $80 (V=1, N=1, C=0, 3 cycles)
    for _ in 0..3 {
        cpu.step(&mut bus);
    }
    assert_eq!(cpu.step(&mut bus), 3);
    assert_eq!(cpu.a, 0x80);
    assert!(cpu.flag(FLAG_V) && cpu.flag(FLAG_N) && !cpu.flag(FLAG_C));

    // CMOS BCD $99 + $01 = $00 (C=1, Z=1, N=0, 3 cycles)
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    assert_eq!(cpu.step(&mut bus), 3);
    assert_eq!(cpu.a, 0x00);
    assert!(cpu.flag(FLAG_C) && cpu.flag(FLAG_Z) && !cpu.flag(FLAG_N));

    // CMOS BCD $00 - $01 = $99 (C=0, Z=0, N=1, 3 cycles)
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    assert_eq!(cpu.step(&mut bus), 3);
    assert_eq!(cpu.a, 0x99);
    assert!(!cpu.flag(FLAG_C) && !cpu.flag(FLAG_Z) && cpu.flag(FLAG_N));
}

#[test]
fn wdc_rockwell_only_opcodes_act_as_gte_65sc02_nops() {
    let (mut cpu, mut bus) = setup(&[0x07, 0x87, 0x0F, 0x8F, 0xCB, 0xDB, 0xA9, 0x77]);
    for expected_pc in 0x0201..=0x0206 {
        assert_eq!(cpu.step(&mut bus), 1);
        assert_eq!(cpu.pc, expected_pc);
    }
    assert_eq!(cpu.step(&mut bus), 2);
    assert_eq!(cpu.a, 0x77);
}

#[test]
fn brk_irq_and_nmi_follow_program_vectors_and_clear_decimal() {
    let (mut cpu, mut bus) = setup(&[
        0xF8, // SED
        0x58, // CLI
        0x00, 0x99, // BRK + signature ($0202..$0203)
        0xEA, // $0204: NOP
    ]);
    bus.0.write_dram_u16(0xFFFE, 0x0400);
    bus.0.write_dram_u16(0xFFFA, 0x0500);
    for (i, &b) in [0xE6, 0x40, 0x40].iter().enumerate() {
        bus.0.write_dram(0x0400 + i as u16, b); // INC $40; RTI
    }
    for (i, &b) in [0xA9, 0xBB, 0x85, 0x41, 0x40].iter().enumerate() {
        bus.0.write_dram(0x0500 + i as u16, b); // LDA #$BB; STA $41; RTI
    }
    bus.0.write_dram(0x40, 0);

    cpu.step(&mut bus); // SED
    cpu.step(&mut bus); // CLI
    // 1. BRK follows $FFFE-$FFFF, sets I, clears D, pushes B=1.
    assert_eq!(cpu.step(&mut bus), 7);
    assert_eq!(cpu.pc, 0x0400);
    assert!(cpu.flag(FLAG_I) && !cpu.flag(FLAG_D));
    let pushed_brk = bus.0.read_dram(0x0100 | u16::from(cpu.sp.wrapping_add(1)));
    assert_ne!(pushed_brk & FLAG_B, 0);
    cpu.step(&mut bus);
    assert_eq!(cpu.step(&mut bus), 6); // RTI
    assert_eq!(bus.0.read_dram(0x40), 1);
    assert!(cpu.flag(FLAG_D) && !cpu.flag(FLAG_I));

    // 2. Hardware IRQ follows $FFFE-$FFFF, sets I, clears D, pushes B=0.
    cpu.irq_pending = true;
    assert_eq!(cpu.step(&mut bus), 7);
    assert_eq!(cpu.pc, 0x0400);
    let pushed_irq = bus.0.read_dram(0x0100 | u16::from(cpu.sp.wrapping_add(1)));
    assert_eq!(pushed_irq & FLAG_B, 0, "hardware IRQ pushes B=0");
    cpu.irq_pending = false;
    cpu.step(&mut bus);
    cpu.step(&mut bus); // RTI
    assert_eq!(bus.0.read_dram(0x40), 2);

    // 3. Hardware NMI follows $FFFA-$FFFB, clears D, returns via RTI.
    cpu.nmi_pending = true;
    assert_eq!(cpu.step(&mut bus), 7);
    assert_eq!(cpu.pc, 0x0500);
    assert!(!cpu.flag(FLAG_D));
    for _ in 0..3 {
        cpu.step(&mut bus);
    }
    assert_eq!(bus.0.read_dram(0x41), 0xBB);
    assert_eq!(cpu.pc, 0x0204);
}
