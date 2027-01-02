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
fn alu8_flags_overflow_halfcarry_and_daa() {
    // LD A, 0x7F; ADD A, 0x01 -> 0x80 (S=1, Z=0, H=1, PV=1, N=0, C=0)
    // SUB 0x01 -> 0x7F (S=0, Z=0, H=1, PV=1, N=1, C=0)
    // LD A, 0x15; ADD A, 0x27 -> 0x3C; DAA -> 0x42 (BCD 15 + 27 = 42)
    let code = [
        0x3E, 0x7F, 0xC6, 0x01, 0xD6, 0x01, 0x3E, 0x15, 0xC6, 0x27, 0x27,
    ];
    let mut bus = FlatBus::new(&code);
    let mut cpu = Z80::new();
    cpu.step(&mut bus);
    assert_eq!(cpu.step(&mut bus), 7); // ADD A, n
    assert_eq!(cpu.a, 0x80);
    assert_eq!(
        cpu.f & (flags::S | flags::Z | flags::H | flags::PV | flags::N | flags::C),
        flags::S | flags::H | flags::PV
    );
    assert_eq!(cpu.step(&mut bus), 7); // SUB n
    assert_eq!(cpu.a, 0x7F);
    assert_eq!(
        cpu.f & (flags::S | flags::Z | flags::H | flags::PV | flags::N | flags::C),
        flags::H | flags::PV | flags::N
    );
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    assert_eq!(cpu.step(&mut bus), 4); // DAA
    assert_eq!(cpu.a, 0x42);
}

#[test]
fn alu16_stack_and_ex_sp_hl() {
    // LD BC, 0x1234 (10 T); LD HL, 0x0FFF (10 T); ADD HL, BC (11 T) -> 0x2233 (H=1, C=0)
    // PUSH HL (11 T); LD HL, 0xABCD (10 T); EX (SP), HL (19 T) -> HL=0x2233, (SP)=0xABCD
    // POP DE (10 T) -> DE=0xABCD; LD (0xC010), HL (16 T); LD HL, 0x0000; LD HL, (0xC010) (16 T)
    let code = [
        0x01, 0x34, 0x12, // LD BC, 0x1234
        0x21, 0xFF, 0x0F, // LD HL, 0x0FFF
        0x09, // ADD HL, BC
        0xE5, // PUSH HL
        0x21, 0xCD, 0xAB, // LD HL, 0xABCD
        0xE3, // EX (SP), HL
        0xD1, // POP DE
        0x22, 0x10, 0xC0, // LD (0xC010), HL
        0x21, 0x00, 0x00, // LD HL, 0
        0x2A, 0x10, 0xC0, // LD HL, (0xC010)
    ];
    let mut bus = FlatBus::new(&code);
    let mut cpu = Z80::new();
    cpu.sp = 0xDFF0;
    let expected = [10u32, 10, 11, 11, 10, 19, 10, 16, 10, 16];
    for &t in &expected {
        assert_eq!(cpu.step(&mut bus), t);
    }
    assert_eq!(cpu.hl(), 0x2233);
    assert_eq!(cpu.de(), 0xABCD);
    assert_eq!(cpu.sp, 0xDFF0);
    assert_ne!(cpu.f & flags::H, 0);
    assert_eq!(cpu.f & flags::C, 0);
}
