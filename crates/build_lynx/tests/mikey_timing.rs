//! Mikey timer, interrupt, and 65SC02 loop timing verification.

use build_lynx::emu::cpu::{Bus, Cpu};
use build_lynx::emu::memory::{DirtyPattern, Memory};
use build_lynx::emu::mikey::{Mikey, TICKS_PER_FRAME_60HZ, TICKS_PER_LINE_60HZ};

struct TimedBus {
    mem: Memory,
    mikey: Mikey,
}

impl Bus for TimedBus {
    fn read(&mut self, addr: u16) -> u8 {
        if (0xFD00..=0xFDFF).contains(&addr) && self.mem.mikey_mapped() {
            self.mikey.read_reg(addr)
        } else {
            self.mem.read_dram(addr)
        }
    }

    fn write(&mut self, addr: u16, value: u8) {
        if (0xFD00..=0xFDFF).contains(&addr) && self.mem.mikey_mapped() {
            self.mikey.write_reg(addr, value);
        } else {
            self.mem.write_dram(addr, value);
        }
    }

    fn sequential_enabled(&self) -> bool {
        self.mem.sequential_enabled()
    }
}

#[test]
fn linked_hcount_and_vcount_fire_at_exact_60hz_master_ticks() {
    let mut mikey = Mikey::new();
    mikey.configure_60hz();
    assert!(!mikey.irq_active());
    assert!(mikey.in_vblank(), "frame begins in VBlank (vcount = 104)");

    // Advance 3 VBlank lines: leaves VBlank onto visible scanline 0 (vcount = 101).
    mikey.advance(TICKS_PER_LINE_60HZ * 3);
    assert_eq!(mikey.hblank_count, 3);
    assert!(!mikey.in_vblank());
    assert_eq!(mikey.visible_scanline(), Some(0));

    // Advance remaining 102 active lines minus 1 tick: still no VBlank IRQ.
    mikey.advance(TICKS_PER_FRAME_60HZ - TICKS_PER_LINE_60HZ * 3 - 1);
    assert_eq!(mikey.vblank_count, 0);
    assert!(!mikey.irq_active());

    // Final tick completes 267,120 ticks (59.90 Hz): Timer 2 wraps 0 -> 104 (START of VBlank!)
    // and asserts VBlank IRQ while in_vblank() is true.
    mikey.advance(1);
    assert_eq!(mikey.total_ticks, TICKS_PER_FRAME_60HZ);
    assert_eq!(mikey.hblank_count, 105);
    assert_eq!(mikey.vblank_count, 1);
    assert!(mikey.in_vblank(), "VBlank IRQ must fire at start of VBlank");
    assert_eq!(mikey.read_reg(0xFD81) & 0x04, 0x04);
    assert!(mikey.irq_active());
    assert!(mikey.dram_refresh_ticks > 4_000);

    // Writing INTRST ($FD80) clears the pending interrupt.
    mikey.write_reg(0xFD80, 0x04);
    assert!(!mikey.irq_active());
}

#[test]
fn known_65sc02_loop_takes_exact_documented_cycles_and_master_ticks() {
    let mut bus = TimedBus {
        mem: Memory::new(DirtyPattern::All55),
        mikey: Mikey::new(),
    };
    bus.mikey.configure_60hz();
    bus.mem.write_dram_u16(0xFFFC, 0x0200);
    for (i, &b) in [0xA2, 0x10, 0xCA, 0xD0, 0xFD].iter().enumerate() {
        bus.mem.write_dram(0x0200 + i as u16, b);
    }

    let mut cpu = Cpu::new();
    cpu.reset(&mut bus);
    let c0 = cpu.cycles;
    let t0 = cpu.master_ticks;
    for _ in 0..33 {
        let before = cpu.master_ticks;
        cpu.step(&mut bus);
        bus.mikey.advance(cpu.master_ticks - before);
    }
    assert_eq!(cpu.x, 0);
    assert_eq!(cpu.pc, 0x0205);
    assert_eq!(cpu.cycles - c0, 81);
    let ticks = cpu.master_ticks - t0;
    assert!((81 * 4..=81 * 5).contains(&ticks));
    assert_eq!(bus.mikey.total_ticks, ticks);
}
