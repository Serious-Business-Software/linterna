use sega8_hw::z80::{Bus, Z80, flags};

struct TestBus {
    mem: [u8; 65536],
    io_writes: Vec<(u8, u8)>,
    io_in: u8,
}

impl TestBus {
    fn new(code: &[u8]) -> Self {
        let mut mem = [0u8; 65536];
        mem[..code.len()].copy_from_slice(code);
        Self {
            mem,
            io_writes: Vec::new(),
            io_in: 0x5A,
        }
    }
}

impl Bus for TestBus {
    fn read(&mut self, addr: u16) -> u8 {
        self.mem[usize::from(addr)]
    }
    fn write(&mut self, addr: u16, val: u8) {
        self.mem[usize::from(addr)] = val;
    }
    fn io_read(&mut self, _port: u8) -> u8 {
        self.io_in
    }
    fn io_write(&mut self, port: u8, val: u8) {
        self.io_writes.push((port, val));
    }
}

#[test]
fn djnz_loop_call_ret_and_cb_ops() {
    // 0x0000: LD B, 4 (7); LD A, 1 (7)
    // 0x0004: CB 27 (SLA A, 8); DJNZ -4 (13 taken x3, 8 not taken) -> A = 16
    // 0x0008: CALL 0x0010 (17); HALT (4)
    // 0x0010: CB C7 (SET 0, A, 8); OUT (0x7F), A (11); RET (10)
    let mut bus = TestBus::new(&[
        0x06, 0x04, 0x3E, 0x01, 0xCB, 0x27, 0x10, 0xFC, 0xCD, 0x10, 0x00, 0x76,
    ]);
    bus.mem[0x0010..0x0015].copy_from_slice(&[0xCB, 0xC7, 0xD3, 0x7F, 0xC9]);
    let mut cpu = Z80::new();
    cpu.sp = 0xDFF0;
    for _ in 0..16 {
        if cpu.halted {
            break;
        }
        cpu.step(&mut bus);
    }
    assert!(cpu.halted);
    assert_eq!(cpu.a, 17);
    assert_eq!(bus.io_writes, vec![(0x7F, 17)]);
    // Exact cycle count: 7+7 + 4*8 + 3*13 + 8 + 17 + 8 + 11 + 10 + 4 = 143 T
    assert_eq!(cpu.cycles, 143);
}

#[test]
fn im1_irq_nmi_and_rst_vectors() {
    // EI (4); NOP (4) -> iff1 enabled after NOP; HALT (4)
    // IRQ jumps to 0x0038 (13 T), where LD A, 0x38; RET
    // NMI jumps to 0x0066 (11 T), where LD B, 0x66; RET
    let mut bus = TestBus::new(&[0xFB, 0x00, 0x76, 0xC7]); // 0xC7 = RST 0x00
    bus.mem[0x0038..0x003B].copy_from_slice(&[0x3E, 0x38, 0xC9]);
    bus.mem[0x0066..0x0069].copy_from_slice(&[0x06, 0x66, 0xC9]);
    let mut cpu = Z80::new();
    cpu.sp = 0xDFF0;
    cpu.im = 1;
    cpu.step(&mut bus); // EI (iff1 still false during delay)
    assert_eq!(cpu.irq(&mut bus), 0);
    cpu.step(&mut bus); // NOP (now iff1=true)
    cpu.step(&mut bus); // HALT
    assert!(cpu.halted);
    assert_eq!(cpu.irq(&mut bus), 13);
    assert!(!cpu.halted);
    assert_eq!(cpu.pc, 0x0038);
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    assert_eq!(cpu.a, 0x38);
    assert_eq!(cpu.nmi(&mut bus), 11);
    assert_eq!(cpu.pc, 0x0066);
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    assert_eq!(cpu.b, 0x66);
    // Test CB BIT flag behavior
    let mut cb_bus = TestBus::new(&[0xCB, 0x47]); // BIT 0, A (A=0x38 -> bit 0 is 0 -> Z=1)
    cpu.pc = 0;
    assert_eq!(cpu.step(&mut cb_bus), 8);
    assert_ne!(cpu.f & flags::Z, 0);
}
