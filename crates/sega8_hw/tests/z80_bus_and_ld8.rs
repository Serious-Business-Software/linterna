use sega8_hw::z80::{Bus, Z80, flags};

struct FlatBus {
    mem: [u8; 65536],
}

impl FlatBus {
    fn new(code: &[u8]) -> Self {
        let mut mem = [0u8; 65536];
        mem[..code.len()].copy_from_slice(code);
        Self { mem }
    }
}

impl Bus for FlatBus {
    fn read(&mut self, addr: u16) -> u8 {
        self.mem[usize::from(addr)]
    }

    fn write(&mut self, addr: u16, val: u8) {
        self.mem[usize::from(addr)] = val;
    }

    fn io_read(&mut self, _port: u8) -> u8 {
        0xFF
    }

    fn io_write(&mut self, _port: u8, _val: u8) {}
}

#[test]
fn reset_and_8bit_loads_with_exact_tstates() {
    // LD A, 0x42 (7 T); LD B, A (4 T); LD (0xC000), A (13 T); LD C, (0xC000) via HL:
    // LD H, 0xC0 (7 T); LD L, 0x00 (7 T); LD C, (HL) (7 T); LD (HL), 0x99 (10 T);
    // EX AF, AF' (4 T); EXX (4 T); NOP (4 T)
    let code = [
        0x3E, 0x42, // LD A, 0x42
        0x47, // LD B, A
        0x32, 0x00, 0xC0, // LD (0xC000), A
        0x26, 0xC0, // LD H, 0xC0
        0x2E, 0x00, // LD L, 0x00
        0x4E, // LD C, (HL)
        0x36, 0x99, // LD (HL), 0x99
        0x08, // EX AF, AF'
        0xD9, // EXX
        0x00, // NOP
    ];
    let mut bus = FlatBus::new(&code);
    let mut cpu = Z80::new();
    assert_eq!(cpu.pc, 0x0000);
    assert_eq!(cpu.sp, 0xFFFF);
    assert_eq!(cpu.im, 0);
    assert_eq!(cpu.af(), 0xFFFF);

    let expected = [7u32, 4, 13, 7, 7, 7, 10, 4, 4, 4];
    for &t in &expected {
        assert_eq!(cpu.step(&mut bus), t);
    }
    assert_eq!(
        cpu.cycles,
        expected.iter().map(|&t| u64::from(t)).sum::<u64>()
    );
    assert_eq!(bus.mem[0xC000], 0x99);
    // After EX AF, AF' and EXX, main A is reset value 0xFF and shadow holds A=0x42, B=0x42, C=0x42
    assert_eq!(cpu.a, 0xFF);
    let mut back = FlatBus::new(&[0x08, 0xD9]);
    cpu.pc = 0;
    cpu.step(&mut back);
    cpu.step(&mut back);
    assert_eq!(cpu.a, 0x42);
    assert_eq!(cpu.b, 0x42);
    assert_eq!(cpu.c, 0x42);
}

#[test]
fn ei_followed_by_di_keeps_interrupts_disabled() {
    let mut bus = FlatBus::new(&[0xFB, 0xF3, 0x00]); // EI; DI; NOP
    let mut cpu = Z80::new();
    cpu.step(&mut bus); // EI (delayed)
    assert!(!cpu.iff1);
    cpu.step(&mut bus); // DI cancels pending EI
    assert!(!cpu.iff1);
    cpu.step(&mut bus); // NOP
    assert!(!cpu.iff1);
}

#[test]
fn flag_ops_and_indirect_bc_de_loads() {
    // LD B, 0xC1; LD C, 0x05; LD A, 0x7A; LD (BC), A (7 T); LD D, 0xC1; LD E, 0x05;
    // LD A, 0x00; LD A, (DE) (7 T); SCF (4 T); CCF (4 T); CPL (4 T)
    let code = [
        0x06, 0xC1, 0x0E, 0x05, 0x3E, 0x7A, 0x02, 0x16, 0xC1, 0x1E, 0x05, 0x3E, 0x00, 0x1A, 0x37,
        0x3F, 0x2F,
    ];
    let mut bus = FlatBus::new(&code);
    let mut cpu = Z80::new();
    for _ in 0..11 {
        cpu.step(&mut bus);
    }
    assert_eq!(bus.mem[0xC105], 0x7A);
    assert_eq!(cpu.a, !0x7A);
    assert_eq!(cpu.f & flags::C, 0);
    assert_ne!(cpu.f & flags::H, 0);
    assert_ne!(cpu.f & flags::N, 0);
}
