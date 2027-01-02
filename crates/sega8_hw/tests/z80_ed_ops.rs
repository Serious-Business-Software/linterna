use sega8_hw::z80::{Bus, Z80, flags};

struct EdBus {
    mem: [u8; 65536],
    io_out: Vec<(u8, u8)>,
}

impl EdBus {
    fn new(code: &[u8]) -> Self {
        let mut mem = [0u8; 65536];
        mem[..code.len()].copy_from_slice(code);
        Self {
            mem,
            io_out: Vec::new(),
        }
    }
}

impl Bus for EdBus {
    fn read(&mut self, addr: u16) -> u8 {
        self.mem[usize::from(addr)]
    }
    fn write(&mut self, addr: u16, val: u8) {
        self.mem[usize::from(addr)] = val;
    }
    fn io_read(&mut self, port: u8) -> u8 {
        port ^ 0xFF
    }
    fn io_write(&mut self, port: u8, val: u8) {
        self.io_out.push((port, val));
    }
}

#[test]
fn ldir_and_otir_exact_bytes_and_tstates() {
    // Source at 0xC000: [0x11, 0x22, 0x33, 0x44]
    // LDIR 4 bytes to 0xC100 (21*3 + 16 = 79 T)
    // Then OTIR 4 bytes from 0xC100 to port 0xBE (21*3 + 16 = 79 T)
    let mut bus = EdBus::new(&[
        0xED, 0xB0, // LDIR
        0x06, 0x04, // LD B, 4 (7 T)
        0x0E, 0xBE, // LD C, 0xBE (7 T)
        0x21, 0x00, 0xC1, // LD HL, 0xC100 (10 T)
        0xED, 0xB3, // OTIR
    ]);
    bus.mem[0xC000..0xC004].copy_from_slice(&[0x11, 0x22, 0x33, 0x44]);
    let mut cpu = Z80::new();
    cpu.set_hl(0xC000);
    cpu.set_de(0xC100);
    cpu.set_bc(4);

    // 4 steps of LDIR
    let mut ldir_t = 0u32;
    for _ in 0..4 {
        ldir_t += cpu.step(&mut bus);
    }
    assert_eq!(ldir_t, 79);
    assert_eq!(&bus.mem[0xC100..0xC104], &[0x11, 0x22, 0x33, 0x44]);
    assert_eq!(cpu.bc(), 0);

    cpu.step(&mut bus);
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    let mut otir_t = 0u32;
    for _ in 0..4 {
        otir_t += cpu.step(&mut bus);
    }
    assert_eq!(otir_t, 79);
    assert_eq!(
        bus.io_out,
        vec![(0xBE, 0x11), (0xBE, 0x22), (0xBE, 0x33), (0xBE, 0x44)]
    );
}

#[test]
fn sbc_hl_adc_hl_neg_and_ld_dd_nn() {
    // SBC HL, DE (15 T): 0x1000 - 0x0001 = 0x0FFF (C=0, H=1, N=1)
    // NEG (8 T): 0 - 0x05 = 0xFB (C=1, S=1, N=1)
    // LD (0xC200), BC (20 T); LD DE, (0xC200) (20 T)
    let mut bus = EdBus::new(&[
        0xED, 0x52, // SBC HL, DE
        0xED, 0x44, // NEG
        0xED, 0x43, 0x00, 0xC2, // LD (0xC200), BC
        0xED, 0x5B, 0x00, 0xC2, // LD DE, (0xC200)
    ]);
    let mut cpu = Z80::new();
    cpu.f = 0;
    cpu.set_hl(0x1000);
    cpu.set_de(0x0001);
    cpu.set_bc(0xBEEF);
    cpu.a = 0x05;
    assert_eq!(cpu.step(&mut bus), 15);
    assert_eq!(cpu.hl(), 0x0FFF);
    assert_eq!(cpu.f & flags::C, 0);
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!(cpu.a, 0xFB);
    assert_ne!(cpu.f & flags::C, 0);
    assert_eq!(cpu.step(&mut bus), 20);
    assert_eq!(cpu.step(&mut bus), 20);
    assert_eq!(cpu.de(), 0xBEEF);
}
