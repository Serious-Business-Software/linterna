use build_nes::emu::bus::{Bus, DirtyPattern, FlatBus};
use build_nes::emu::cpu::{Cpu, flags};

struct WriteLogBus {
    inner: FlatBus,
    writes: Vec<(u16, u8)>,
}

impl WriteLogBus {
    fn new() -> Self {
        Self {
            inner: FlatBus::new(DirtyPattern::All55),
            writes: Vec::new(),
        }
    }
}

impl Bus for WriteLogBus {
    fn read(&mut self, addr: u16) -> u8 {
        self.inner.read(addr)
    }

    fn write(&mut self, addr: u16, val: u8) {
        self.writes.push((addr, val));
        self.inner.write(addr, val);
    }
}

#[test]
fn rmw_instruction_emits_unmodified_dummy_write_before_result() {
    let mut bus = WriteLogBus::new();
    bus.inner.write(0xFFFC, 0x00);
    bus.inner.write(0xFFFD, 0x80);
    bus.inner.write(0x8000, 0xE6); // INC $20
    bus.inner.write(0x8001, 0x20);
    bus.inner.write(0x0020, 0x41);

    let mut cpu = Cpu::new();
    cpu.reset(&mut bus);
    bus.writes.clear();

    assert_eq!(cpu.step(&mut bus), 5);
    assert_eq!(bus.writes, vec![(0x0020, 0x41), (0x0020, 0x42)]);
}

#[test]
fn warm_reset_decrements_sp_by_three_and_preserves_flags() {
    let mut bus = FlatBus::new(DirtyPattern::All55);
    bus.write(0xFFFC, 0x00);
    bus.write(0xFFFD, 0x80);

    let mut cpu = Cpu::new();
    cpu.reset(&mut bus);
    assert_eq!(cpu.sp, 0xFD);

    cpu.set_flag(flags::CARRY, true);
    cpu.set_flag(flags::ZERO, true);
    cpu.sp = 0x80;
    cpu.reset(&mut bus);
    assert_eq!(cpu.sp, 0x7D);
    assert!(cpu.flag(flags::CARRY));
    assert!(cpu.flag(flags::ZERO));
    assert!(cpu.flag(flags::INTERRUPT));
    assert!(cpu.flag(flags::UNUSED));
}

#[test]
fn jsr_fetches_low_byte_pushes_return_then_fetches_high_byte() {
    // Place JSR at $01FC with SP=$FD:
    // fetch op at $01FC, fetch lo ($34) at $01FD, push hi ($01) to $01FD, push lo ($FE) to $01FC,
    // then fetch hi from $01FE (which is untouched $92 -> jumps to $9234).
    // If SP=$FE instead, pushing hi ($01) overwrites $01FE before hi is fetched -> jumps to $0134!
    let mut bus = FlatBus::new(DirtyPattern::All55);
    bus.write(0x01FC, 0x20); // JSR
    bus.write(0x01FD, 0x34); // lo
    bus.write(0x01FE, 0x92); // hi (overwritten by push of hi=$01 when SP=$FE)

    let mut cpu = Cpu::new();
    cpu.pc = 0x01FC;
    cpu.sp = 0xFE;
    assert_eq!(cpu.step(&mut bus), 6);
    assert_eq!(cpu.pc, 0x0134);
    assert_eq!(cpu.sp, 0xFC);
}
