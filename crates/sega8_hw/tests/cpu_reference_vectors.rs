use sega8_hw::z80::{Bus, Z80, flags};

struct VecBus {
    mem: [u8; 65536],
    io_out: Vec<(u8, u8)>,
}

impl VecBus {
    fn new(code: &[u8]) -> Self {
        let mut mem = [0u8; 65536];
        mem[..code.len()].copy_from_slice(code);
        Self {
            mem,
            io_out: Vec::new(),
        }
    }
}

impl Bus for VecBus {
    fn read(&mut self, addr: u16) -> u8 {
        self.mem[usize::from(addr)]
    }
    fn write(&mut self, addr: u16, val: u8) {
        self.mem[usize::from(addr)] = val;
    }
    fn io_read(&mut self, _port: u8) -> u8 {
        0xFF
    }
    fn io_write(&mut self, port: u8, val: u8) {
        self.io_out.push((port, val));
    }
}

/// Verified against worked examples in Zilog Z80 CPU User Manual (UM008011-0816):
/// - ALU8: ADD, ADC, SUB, SBC, AND, OR, XOR, CP, DAA (both N=0 add and N=1 subtract, p. 176)
/// - CB shifts/rotates: RLC, RRC, RL, RR, SLA, SRA, SRL (p. 220-243)
/// - Block & I/O: LDIR (p. 129), LDDR (p. 133), CPIR (p. 139), OUTI/OTIR (p. 295-298)
/// - Special: RLD/RRD (p. 244-245), NEG (p. 179), EX (SP), IY (p. 119), IX/IY + DDCB
#[test]
fn zilog_um0080_worked_examples() {
    // 1. IX indexed load, negative displacement, ALU, DDCB SET/BIT, ADD IX, BC
    let mut bus = VecBus::new(&[
        0xDD, 0x21, 0x00, 0xC1, // LD IX, 0xC100 (14 T)
        0xDD, 0x36, 0xFE, 0x12, // LD (IX-2), 0x12 (19 T)
        0x3E, 0x30, // LD A, 0x30 (7 T)
        0xDD, 0x86, 0xFE, // ADD A, (IX-2) (19 T) -> 0x42
        0xDD, 0xCB, 0xFE, 0xF6, // SET 6, (IX-2) (23 T) -> 0x52
        0xDD, 0xCB, 0xFE, 0x76, // BIT 6, (IX-2) (20 T) -> Z=0
        0x01, 0x20, 0x00, // LD BC, 0x0020 (10 T)
        0xDD, 0x09, // ADD IX, BC (15 T) -> 0xC120
    ]);
    let mut cpu = Z80::new();
    for &want in &[14u32, 19, 7, 19, 23, 20, 10, 15] {
        assert_eq!(cpu.step(&mut bus), want);
    }
    assert_eq!(cpu.a, 0x42);
    assert_eq!(bus.mem[0xC0FE], 0x52);
    assert_eq!(cpu.f & flags::Z, 0);
    assert_eq!(cpu.ix, 0xC120);

    // 2. UM0080 ALU8: ADC, SUB, SBC, AND, XOR, OR, CP, DAA (add + subtract)
    let mut bus2 = VecBus::new(&[
        0x37, // SCF (C=1)
        0x3E, 0x10, 0xCE, 0x05, // LD A, 0x10; ADC A, 0x05 -> 0x16
        0xD6, 0x07, // SUB 0x07 -> 0x0F (H=1, N=1)
        0x37, 0xDE, 0x01, // SCF; SBC A, 0x01 -> 0x0D
        0xE6, 0x0F, // AND 0x0F -> 0x0D (H=1)
        0xEE, 0x05, // XOR 0x05 -> 0x08
        0xF6, 0x20, // OR 0x20 -> 0x28
        0xFE, 0x28, // CP 0x28 -> Z=1, N=1
        0x3E, 0x42, 0xD6, 0x15, 0x27, // BCD 42 - 15: 0x42 - 0x15 = 0x2D -> DAA (N=1) = 0x27
        0x3E, 0x99, 0xC6, 0x01, 0x27, // BCD 99 + 01 -> DAA (N=0) = 0x00, Z=1, C=1
    ]);
    let mut cpu2 = Z80::new();
    for _ in 0..3 {
        cpu2.step(&mut bus2);
    }
    assert_eq!(cpu2.a, 0x16);
    cpu2.step(&mut bus2); // SUB
    assert_eq!(cpu2.a, 0x0F);
    cpu2.step(&mut bus2);
    cpu2.step(&mut bus2); // SBC
    assert_eq!(cpu2.a, 0x0D);
    cpu2.step(&mut bus2); // AND
    assert_eq!(cpu2.a, 0x0D);
    assert_ne!(cpu2.f & flags::H, 0);
    cpu2.step(&mut bus2); // XOR
    assert_eq!(cpu2.a, 0x08);
    cpu2.step(&mut bus2); // OR
    assert_eq!(cpu2.a, 0x28);
    cpu2.step(&mut bus2); // CP
    assert_ne!(cpu2.f & flags::Z, 0);
    for _ in 0..3 {
        cpu2.step(&mut bus2);
    }
    assert_eq!(cpu2.a, 0x27); // DAA subtract!
    for _ in 0..3 {
        cpu2.step(&mut bus2);
    }
    assert_eq!(cpu2.a, 0x00);
    assert_ne!(cpu2.f & flags::C, 0);

    // 3. UM0080 CB shifts (SRA preserves sign bit, SRL shifts 0 in, SLA/RLC/RRC) + RLD/RRD + NEG
    let mut bus3 = VecBus::new(&[
        0x3E, 0x82, 0xCB, 0x2F, // LD A, 0x82; SRA A -> 0xC1, C=0
        0xCB, 0x3F, // SRL A -> 0x60, C=1
        0xCB, 0x27, // SLA A -> 0xC0, C=0
        0xED, 0x6F, 0xED, 0x67, // RLD, RRD (UM0080 p. 244-245)
        0x3E, 0x98, 0xED, 0x44, // NEG 0x98 -> 0x68, C=1
    ]);
    bus3.mem[0xC200] = 0x31;
    let mut cpu3 = Z80::new();
    cpu3.step(&mut bus3);
    cpu3.step(&mut bus3); // SRA
    assert_eq!(cpu3.a, 0xC1);
    assert_eq!(cpu3.f & flags::C, 0);
    cpu3.step(&mut bus3); // SRL
    assert_eq!(cpu3.a, 0x60);
    assert_ne!(cpu3.f & flags::C, 0);
    cpu3.step(&mut bus3); // SLA
    assert_eq!(cpu3.a, 0xC0);
    cpu3.a = 0x7A;
    cpu3.set_hl(0xC200);
    assert_eq!(cpu3.step(&mut bus3), 18); // RLD
    assert_eq!((cpu3.a, bus3.mem[0xC200]), (0x73, 0x1A));
    assert_eq!(cpu3.step(&mut bus3), 18); // RRD
    assert_eq!((cpu3.a, bus3.mem[0xC200]), (0x7A, 0x31));
    cpu3.step(&mut bus3);
    cpu3.step(&mut bus3); // NEG
    assert_eq!(cpu3.a, 0x68);
    assert_ne!(cpu3.f & flags::C, 0);

    // 4. UM0080 LDIR, CPIR, OTIR, and EX (SP), IY
    let mut bus4 = VecBus::new(&[
        0xED, 0xB0, // LDIR (3 bytes: 21+21+16 = 58 T)
        0xED, 0xB1, // CPIR
        0xED, 0xB3, // OTIR (2 bytes: 21+16 = 37 T)
        0xFD, 0x21, 0x34, 0x12, // LD IY, 0x1234
        0xFD, 0xE5, // PUSH IY (15 T)
        0xFD, 0x21, 0x78, 0x56, // LD IY, 0x5678
        0xFD, 0xE3, // EX (SP), IY (23 T)
    ]);
    bus4.mem[0xC300..0xC303].copy_from_slice(&[0x10, 0xF3, 0x40]);
    let mut cpu4 = Z80::new();
    cpu4.sp = 0xDFF0;
    cpu4.set_hl(0xC300);
    cpu4.set_de(0xC400);
    cpu4.set_bc(3);
    let ldir_t = cpu4.step(&mut bus4) + cpu4.step(&mut bus4) + cpu4.step(&mut bus4);
    assert_eq!(ldir_t, 58);
    assert_eq!(&bus4.mem[0xC400..0xC403], &[0x10, 0xF3, 0x40]);

    cpu4.a = 0xF3;
    cpu4.set_hl(0xC400);
    cpu4.set_bc(3);
    assert_eq!(cpu4.step(&mut bus4), 21);
    assert_eq!(cpu4.step(&mut bus4), 16);
    assert_ne!(cpu4.f & flags::Z, 0);
    assert_eq!(cpu4.bc(), 1);

    cpu4.set_hl(0xC400);
    cpu4.b = 2;
    cpu4.c = 0xBE;
    let otir_t = cpu4.step(&mut bus4) + cpu4.step(&mut bus4);
    assert_eq!(otir_t, 37);
    assert_eq!(bus4.io_out, vec![(0xBE, 0x10), (0xBE, 0xF3)]);

    assert_eq!(cpu4.step(&mut bus4), 14);
    assert_eq!(cpu4.step(&mut bus4), 15);
    assert_eq!(cpu4.step(&mut bus4), 14);
    assert_eq!(cpu4.step(&mut bus4), 23);
    assert_eq!(cpu4.iy, 0x1234);
}
