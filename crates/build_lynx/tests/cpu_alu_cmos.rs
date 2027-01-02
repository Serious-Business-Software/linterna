use build_lynx::emu::cpu::{Bus, Cpu, FLAG_C, FLAG_N, FLAG_V, FLAG_Z};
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

fn run_code(code: &[u8], init_zp: &[(u8, u8)]) -> (Cpu, FlatBus) {
    let mut bus = FlatBus(Memory::new(DirtyPattern::All55));
    bus.0.write_dram_u16(0xFFFC, 0x0200);
    for &(addr, val) in init_zp {
        bus.0.write_dram(u16::from(addr), val);
    }
    for (i, &b) in code.iter().enumerate() {
        bus.0.write_dram(0x0200 + i as u16, b);
    }
    let mut cpu = Cpu::new();
    cpu.reset(&mut bus);
    (cpu, bus)
}

#[test]
fn binary_and_cmos_bcd_adc_sbc() {
    // Binary overflow: $7F + $01 = $80 (V=1, N=1, C=0), then SED; CLC; LDA #$19; ADC #$25 -> $44 (3 cyc BCD!)
    let (mut cpu, mut bus) = run_code(
        &[
            0x18, // CLC
            0xA9, 0x7F, // LDA #$7F
            0x69, 0x01, // ADC #$01 -> $80, V=1, N=1
            0xF8, // SED
            0x18, // CLC
            0xA9, 0x19, // LDA #$19
            0x69, 0x25, // ADC #$25 -> $44 (3 cycles in CMOS BCD)
            0x38, // SEC
            0xA9, 0x40, // LDA #$40
            0xE9, 0x01, // SBC #$01 -> $39, C=1 (3 cycles in CMOS BCD)
        ],
        &[],
    );
    cpu.step(&mut bus); // CLC
    cpu.step(&mut bus); // LDA #$7F
    assert_eq!(cpu.step(&mut bus), 2); // ADC #$01 binary
    assert_eq!(cpu.a, 0x80);
    assert!(cpu.flag(FLAG_V) && cpu.flag(FLAG_N) && !cpu.flag(FLAG_C));

    cpu.step(&mut bus); // SED
    cpu.step(&mut bus); // CLC
    cpu.step(&mut bus); // LDA #$19
    assert_eq!(cpu.step(&mut bus), 3, "CMOS BCD ADC takes +1 cycle");
    assert_eq!(cpu.a, 0x44);
    assert!(!cpu.flag(FLAG_C) && !cpu.flag(FLAG_Z) && !cpu.flag(FLAG_N));

    cpu.step(&mut bus); // SEC
    cpu.step(&mut bus); // LDA #$40
    assert_eq!(cpu.step(&mut bus), 3, "CMOS BCD SBC takes +1 cycle");
    assert_eq!(cpu.a, 0x39);
    assert!(cpu.flag(FLAG_C));
}

#[test]
fn cmos_ina_dea_bit_imm_trb_tsb_and_shifts() {
    // BIT #imm must NOT modify N or V! TSB sets bits, TRB clears bits.
    let (mut cpu, mut bus) = run_code(
        &[
            0xA9, 0x0F, // LDA #$0F
            0x1A, // INA -> $10 (2 cyc)
            0x3A, // DEA -> $0F (2 cyc)
            0x89, 0xC0, // BIT #$C0 -> Z=1, N/V untouched (2 cyc)
            0x04, 0x10, // TSB $10 ($30 | $0F = $3F, Z=1 because $0F & $30 == 0) (5 cyc)
            0x14, 0x10, // TRB $10 ($3F & !$0F = $30, Z=0 because $0F & $3F != 0) (5 cyc)
            0x0A, // ASL A -> $1E (2 cyc)
            0x4A, // LSR A -> $0F (2 cyc)
        ],
        &[(0x10, 0x30)],
    );
    cpu.step(&mut bus); // LDA #$0F
    assert_eq!(cpu.step(&mut bus), 2);
    assert_eq!(cpu.a, 0x10);
    assert_eq!(cpu.step(&mut bus), 2);
    assert_eq!(cpu.a, 0x0F);

    assert_eq!(cpu.step(&mut bus), 2); // BIT #$C0
    assert!(cpu.flag(FLAG_Z) && !cpu.flag(FLAG_N) && !cpu.flag(FLAG_V));

    assert_eq!(cpu.step(&mut bus), 5); // TSB $10
    assert_eq!(bus.0.read_dram(0x10), 0x3F);
    assert!(cpu.flag(FLAG_Z));

    assert_eq!(cpu.step(&mut bus), 5); // TRB $10
    assert_eq!(bus.0.read_dram(0x10), 0x30);
    assert!(!cpu.flag(FLAG_Z));

    assert_eq!(cpu.step(&mut bus), 2); // ASL A
    assert_eq!(cpu.a, 0x1E);
    assert_eq!(cpu.step(&mut bus), 2); // LSR A
    assert_eq!(cpu.a, 0x0F);
}
