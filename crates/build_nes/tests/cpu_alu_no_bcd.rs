use build_nes::emu::bus::{Bus, DirtyPattern, FlatBus};
use build_nes::emu::cpu::{Cpu, flags};

fn setup(code: &[u8]) -> (Cpu, FlatBus) {
    let mut bus = FlatBus::new(DirtyPattern::AllFf);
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
fn ricoh_2a03_adc_and_sbc_ignore_decimal_flag() {
    // SED; CLC; LDA #$09; ADC #$09 -> $12 in binary (would be $18 in BCD!)
    // SEC; SBC #$0A -> $08 in binary (would be $02 in BCD!)
    let (mut cpu, mut bus) = setup(&[
        0xF8, // SED (2)
        0x18, // CLC (2)
        0xA9, 0x09, // LDA #$09 (2)
        0x69, 0x09, // ADC #$09 (2) -> $12
        0x38, // SEC (2)
        0xE9, 0x0A, // SBC #$0A (2) -> $08
    ]);
    for _ in 0..4 {
        assert_eq!(cpu.step(&mut bus), 2);
    }
    assert!(cpu.flag(flags::DECIMAL));
    assert_eq!(cpu.a, 0x12);
    assert!(!cpu.flag(flags::CARRY));
    assert!(!cpu.flag(flags::OVERFLOW));

    assert_eq!(cpu.step(&mut bus), 2);
    assert_eq!(cpu.step(&mut bus), 2);
    assert_eq!(cpu.a, 0x08);
    assert!(cpu.flag(flags::CARRY));
    assert!(!cpu.flag(flags::OVERFLOW));
}

#[test]
fn signed_overflow_bit_compare_shifts_and_rmw() {
    // CLC; LDA #$50; ADC #$50 -> $A0 (V=1, N=1, C=0)
    // BIT $10 (val $C0 -> N=1, V=1, Z=0 since $A0 & $C0 = $80)
    // ASL A (2) -> $40 (C=1, N=0)
    // ROR $10 (5) -> $E0 (C=0, N=1)
    // INC $10 (5) -> $E1
    // CMP #$40 (2) -> Z=1, C=1
    let (mut cpu, mut bus) = setup(&[
        0x18, // CLC (2)
        0xA9, 0x50, // LDA #$50 (2)
        0x69, 0x50, // ADC #$50 (2)
        0x24, 0x10, // BIT $10 (3)
        0x0A, // ASL A (2)
        0x66, 0x10, // ROR $10 (5)
        0xE6, 0x10, // INC $10 (5)
        0xC9, 0x40, // CMP #$40 (2)
    ]);
    bus.write(0x0010, 0xC0);

    let cyc = [2, 2, 2, 3, 2, 5, 5, 2];
    for (i, &want) in cyc.iter().enumerate() {
        assert_eq!(cpu.step(&mut bus), want, "step {i}");
        if i == 2 {
            assert_eq!(cpu.a, 0xA0);
            assert!(cpu.flag(flags::OVERFLOW));
            assert!(cpu.flag(flags::NEGATIVE));
            assert!(!cpu.flag(flags::CARRY));
        } else if i == 3 {
            assert!(cpu.flag(flags::NEGATIVE));
            assert!(cpu.flag(flags::OVERFLOW));
            assert!(!cpu.flag(flags::ZERO));
        }
    }
    assert_eq!(bus.read(0x0010), 0xE1);
    assert!(cpu.flag(flags::ZERO));
    assert!(cpu.flag(flags::CARRY));
    assert!(!cpu.flag(flags::NEGATIVE));
}
