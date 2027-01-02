use build_lynx::emu::cpu::{Bus, Cpu, FLAG_C, FLAG_D, FLAG_I, FLAG_N, FLAG_Z};
use build_lynx::emu::memory::{DirtyPattern, Memory};

struct FlatBus {
    mem: Memory,
}

impl FlatBus {
    fn new(pattern: DirtyPattern) -> Self {
        Self {
            mem: Memory::new(pattern),
        }
    }

    fn load(&mut self, addr: u16, bytes: &[u8]) {
        for (i, &b) in bytes.iter().enumerate() {
            self.mem.write_dram(addr.wrapping_add(i as u16), b);
        }
    }
}

impl Bus for FlatBus {
    fn read(&mut self, addr: u16) -> u8 {
        self.mem.read_dram(addr)
    }

    fn write(&mut self, addr: u16, value: u8) {
        self.mem.write_dram(addr, value);
    }

    fn sequential_enabled(&self) -> bool {
        self.mem.sequential_enabled()
    }
}

#[test]
fn reset_and_load_store_cmos_stack_ops() {
    let mut bus = FlatBus::new(DirtyPattern::AllFf);
    bus.mem.write_dram_u16(0xFFFC, 0x0200);
    // LDA #$42; STA $10; LDX #$10; PHX; STZ $10; LDA ($20); PLY; NOP
    bus.mem.write_dram_u16(0x0020, 0x0300);
    bus.mem.write_dram(0x0300, 0x80);
    bus.load(
        0x0200,
        &[
            0xA9, 0x42, // LDA #$42 (2 cyc)
            0x85, 0x10, // STA $10  (3 cyc)
            0xA2, 0x10, // LDX #$10 (2 cyc)
            0xDA, // PHX      (3 cyc)
            0x64, 0x10, // STZ $10  (3 cyc)
            0xB2, 0x20, // LDA ($20)(5 cyc)
            0x7A, // PLY      (4 cyc)
            0x38, // SEC      (2 cyc)
            0xEA, // NOP      (2 cyc)
        ],
    );

    let mut cpu = Cpu::new();
    cpu.reset(&mut bus);
    assert_eq!(cpu.pc, 0x0200);
    assert!(cpu.flag(FLAG_I));
    assert!(!cpu.flag(FLAG_D));

    assert_eq!(cpu.step(&mut bus), 2);
    assert_eq!(cpu.a, 0x42);
    assert!(!cpu.flag(FLAG_Z) && !cpu.flag(FLAG_N));

    assert_eq!(cpu.step(&mut bus), 3);
    assert_eq!(bus.mem.read_dram(0x0010), 0x42);

    assert_eq!(cpu.step(&mut bus), 2);
    assert_eq!(cpu.x, 0x10);

    assert_eq!(cpu.step(&mut bus), 3); // PHX
    assert_eq!(cpu.step(&mut bus), 3); // STZ $10
    assert_eq!(bus.mem.read_dram(0x0010), 0x00);

    assert_eq!(cpu.step(&mut bus), 5); // LDA ($20)
    assert_eq!(cpu.a, 0x80);
    assert!(cpu.flag(FLAG_N));

    assert_eq!(cpu.step(&mut bus), 4); // PLY
    assert_eq!(cpu.y, 0x10);

    assert_eq!(cpu.step(&mut bus), 2); // SEC
    assert!(cpu.flag(FLAG_C));

    assert_eq!(cpu.step(&mut bus), 2); // NOP
}

#[test]
fn sequential_vs_non_sequential_master_ticks() {
    let mut bus = FlatBus::new(DirtyPattern::All55);
    bus.mem.write_dram_u16(0xFFFC, 0x0200);
    // LDA #$11 (fetches $0200 non-seq [5], $0201 seq [4] = 9 ticks when sequential enabled)
    bus.load(0x0200, &[0xA9, 0x11, 0xA9, 0x22]);

    let mut cpu = Cpu::new();
    cpu.reset(&mut bus);
    let t0 = cpu.master_ticks;
    cpu.step(&mut bus);
    let seq_ticks = cpu.master_ticks - t0;
    assert_eq!(
        seq_ticks, 9,
        "expected 5 + 4 master ticks with sequential enabled"
    );

    // Disable sequential mode via MAPCTL bit 7 -> every access is 5 ticks (5 + 5 = 10).
    bus.mem.set_mapctl(0x80);
    let t1 = cpu.master_ticks;
    cpu.step(&mut bus);
    let nonseq_ticks = cpu.master_ticks - t1;
    assert_eq!(
        nonseq_ticks, 10,
        "expected 5 + 5 master ticks with sequential disabled"
    );
}
