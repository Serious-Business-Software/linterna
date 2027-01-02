use build_nes::emu::bus::{Bus, DirtyPattern, FlatBus};
use build_nes::emu::cpu::{Cpu, flags};

fn setup(start: u16, code: &[u8]) -> (Cpu, FlatBus) {
    let mut bus = FlatBus::new(DirtyPattern::All55);
    for (i, &b) in code.iter().enumerate() {
        bus.write(start.wrapping_add(i as u16), b);
    }
    bus.write(0xFFFC, start as u8);
    bus.write(0xFFFD, (start >> 8) as u8);
    let mut cpu = Cpu::new();
    cpu.reset(&mut bus);
    (cpu, bus)
}

#[test]
fn branches_count_not_taken_same_page_and_page_cross() {
    // At $80F8:
    // $80F8: LDA #$00 (2) -> PC=$80FA, Z=1
    // $80FA: BNE +2   (2: not taken) -> PC=$80FC
    // $80FC: BEQ +6   (4: PC=$80FE + 6 = $8104, page cross)
    // $8104: BEQ +2   (3: PC=$8106 + 2 = $8108, same page)
    let (mut cpu, mut bus) = setup(0x80F8, &[0xA9, 0x00, 0xD0, 0x02, 0xF0, 0x06]);
    bus.write(0x8104, 0xF0);
    bus.write(0x8105, 0x02);

    assert_eq!(cpu.step(&mut bus), 2); // LDA #$00
    assert_eq!(cpu.step(&mut bus), 2); // BNE not taken
    assert_eq!(cpu.pc, 0x80FC);
    assert_eq!(cpu.step(&mut bus), 4); // BEQ taken across page ($80FE -> $8104)
    assert_eq!(cpu.pc, 0x8104);
    assert_eq!(cpu.step(&mut bus), 3); // BEQ taken same page ($8106 -> $8108)
    assert_eq!(cpu.pc, 0x8108);
}

#[test]
fn jmp_indirect_reproduces_nmos_page_wrap_bug() {
    // JMP ($02FF): low byte from $02FF, high byte from $0200 (not $0300!)
    let (mut cpu, mut bus) = setup(0x8000, &[0x6C, 0xFF, 0x02]);
    bus.write(0x02FF, 0x34);
    bus.write(0x0200, 0x92);
    bus.write(0x0300, 0xAA);

    assert_eq!(cpu.step(&mut bus), 5);
    assert_eq!(cpu.pc, 0x9234);
}

#[test]
fn jsr_rts_and_brk_nmi_irq_follow_hardware_vectors() {
    // $8000: CLI (2); JSR $8010 (6); BRK (7); padding $00; LDA #$77 (2)
    // $8010: LDA #$11 (2); RTS (6)
    // IRQ/BRK handler at $9000: LDA #$99 (2); RTI (6)
    // NMI handler at $9100: LDX #$44 (2); RTI (6)
    let (mut cpu, mut bus) = setup(0x8000, &[0x58, 0x20, 0x10, 0x80, 0x00, 0x00, 0xA9, 0x77]);
    bus.write(0x8010, 0xA9);
    bus.write(0x8011, 0x11);
    bus.write(0x8012, 0x60);

    bus.write(0xFFFE, 0x00);
    bus.write(0xFFFF, 0x90);
    bus.write(0x9000, 0xA9);
    bus.write(0x9001, 0x99);
    bus.write(0x9002, 0x40); // RTI

    bus.write(0xFFFA, 0x00);
    bus.write(0xFFFB, 0x91);
    bus.write(0x9100, 0xA2);
    bus.write(0x9101, 0x44);
    bus.write(0x9102, 0x40); // RTI

    assert_eq!(cpu.step(&mut bus), 2); // CLI
    assert_eq!(cpu.step(&mut bus), 6); // JSR $8010
    assert_eq!(cpu.pc, 0x8010);
    assert_eq!(cpu.step(&mut bus), 2); // LDA #$11
    assert_eq!(cpu.step(&mut bus), 6); // RTS -> $8004
    assert_eq!(cpu.pc, 0x8004);

    // BRK follows $FFFE/$FFFF vector and does not jam the emulator
    assert_eq!(cpu.step(&mut bus), 7);
    assert!(!cpu.jammed);
    assert_eq!(cpu.pc, 0x9000);
    assert!(cpu.flag(flags::INTERRUPT));
    assert_eq!(cpu.irq(&mut bus), 0); // masked while I=1
    assert_eq!(cpu.step(&mut bus), 2); // LDA #$99
    assert_eq!(cpu.step(&mut bus), 6); // RTI -> $8006, I restored to 0
    assert_eq!(cpu.pc, 0x8006);
    assert!(!cpu.flag(flags::INTERRUPT));

    // NMI follows $FFFA/$FFFB even if I=1, and IRQ fires now that I=0
    assert_eq!(cpu.nmi(&mut bus), 7);
    assert_eq!(cpu.pc, 0x9100);
    assert_eq!(cpu.step(&mut bus), 2); // LDX #$44
    assert_eq!(cpu.step(&mut bus), 6); // RTI -> $8006
    assert_eq!(cpu.x, 0x44);

    assert_eq!(cpu.irq(&mut bus), 7);
    assert_eq!(cpu.pc, 0x9000);
    assert_eq!(cpu.step(&mut bus), 2);
    assert_eq!(cpu.step(&mut bus), 6);
    assert_eq!(cpu.step(&mut bus), 2); // LDA #$77
    assert_eq!(cpu.a, 0x77);
}
