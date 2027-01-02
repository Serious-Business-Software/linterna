use build_nes::emu::bus::{Bus, DirtyPattern, FlatBus};
use build_nes::emu::cpu::{Cpu, flags};

fn setup(code: &[u8]) -> (Cpu, FlatBus) {
    let mut bus = FlatBus::new(DirtyPattern::All55);
    for (i, &b) in code.iter().enumerate() {
        bus.write(0x8000u16.wrapping_add(i as u16), b);
    }
    bus.write(0xFFFC, 0x00);
    bus.write(0xFFFD, 0x80);
    let mut cpu = Cpu::new();
    cpu.reset(&mut bus);
    (cpu, bus)
}

#[test]
fn loads_stores_and_page_cross_cycle_penalties() {
    // LDX #$05; LDA $02FE,X (page cross: 5 cyc); STA $0300,X (always 5 cyc);
    // LDY #$01; LDA ($FE),Y (zp wrap + page cross: 6 cyc)
    let (mut cpu, mut bus) = setup(&[
        0xA2, 0x05, // LDX #$05 (2)
        0xBD, 0xFE, 0x02, // LDA $02FE,X -> $0303 (5: page cross)
        0x9D, 0x00, 0x03, // STA $0300,X -> $0305 (5)
        0xA0, 0x01, // LDY #$01 (2)
        0xB1, 0xFE, // LDA ($FE),Y (6: page cross)
    ]);
    bus.write(0x0303, 0x84);
    bus.write(0x00FE, 0xFF);
    bus.write(0x00FF, 0x04);
    bus.write(0x0500, 0x00);

    assert_eq!(cpu.step(&mut bus), 2);
    assert_eq!(cpu.x, 0x05);
    assert_eq!(cpu.step(&mut bus), 5);
    assert_eq!(cpu.a, 0x84);
    assert!(cpu.flag(flags::NEGATIVE));
    assert!(!cpu.flag(flags::ZERO));

    assert_eq!(cpu.step(&mut bus), 5);
    assert_eq!(bus.read(0x0305), 0x84);

    assert_eq!(cpu.step(&mut bus), 2);
    assert_eq!(cpu.step(&mut bus), 6);
    assert_eq!(cpu.a, 0x00);
    assert!(cpu.flag(flags::ZERO));
    assert!(!cpu.flag(flags::NEGATIVE));
}

#[test]
fn transfers_stack_and_flags_match_nmos_6502() {
    // LDA #$7F; TAX; TAY; PHA; SED; SEC; PHP; CLD; CLC; PLP; PLA; TXS; TSX
    let (mut cpu, mut bus) = setup(&[
        0xA9, 0x7F, // LDA #$7F (2)
        0xAA, // TAX (2)
        0xA8, // TAY (2)
        0x48, // PHA (3)
        0xF8, // SED (2)
        0x38, // SEC (2)
        0x08, // PHP (3) - pushes B|U set
        0xD8, // CLD (2)
        0x18, // CLC (2)
        0x28, // PLP (4) - restores D|C, clears B, keeps U
        0x68, // PLA (4)
        0x9A, // TXS (2)
        0xBA, // TSX (2)
    ]);
    let expected = [2, 2, 2, 3, 2, 2, 3, 2, 2, 4, 4, 2, 2];
    for &cyc in &expected {
        assert_eq!(cpu.step(&mut bus), cyc);
    }
    assert_eq!(cpu.a, 0x7F);
    assert_eq!(cpu.x, 0x7F);
    assert_eq!(cpu.y, 0x7F);
    assert_eq!(cpu.sp, 0x7F);
    assert!(cpu.flag(flags::DECIMAL));
    assert!(cpu.flag(flags::CARRY));
    assert!(cpu.flag(flags::UNUSED));
    assert!(!cpu.flag(flags::BREAK));
    // Verify PHP pushed both BREAK and UNUSED bits onto stack at $01FC
    let pushed_p = bus.read(0x01FC);
    assert_ne!(pushed_p & flags::BREAK, 0);
    assert_ne!(pushed_p & flags::UNUSED, 0);
}
