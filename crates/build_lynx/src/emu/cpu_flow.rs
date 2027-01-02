//! GTE/CMD 65SC02 branches, jumps, subroutines, interrupts/traps, and CMOS undefined NOPs.
//!
//! Mikey's GTE/CMD 65SC02 omits WDC/Rockwell `RMB`/`SMB`/`BBR`/`BBS`/`WAI`/`STP`; all undefined
//! opcodes execute as documented GTE 65SC02 NOPs without modifying registers or memory.

use super::cpu::{Bus, Cpu, FLAG_B, FLAG_C, FLAG_D, FLAG_I, FLAG_N, FLAG_U, FLAG_V, FLAG_Z};

impl Cpu {
    /// Services `NMI` (`$FFFA`), `IRQ` (`$FFFE`), or `BRK` (`$FFFE`, `set_b = true`) in 7 cycles.
    /// On CMOS 65SC02, `D` is cleared and `I` is set.
    pub fn service_interrupt(&mut self, bus: &mut impl Bus, vector: u16, set_b: bool) {
        let [lo, hi] = self.pc.to_le_bytes();
        self.push(bus, hi);
        self.push(bus, lo);
        let status = (self.p & !FLAG_B) | FLAG_U | if set_b { FLAG_B } else { 0 };
        self.push(bus, status);
        self.set_flag(FLAG_I, true);
        self.set_flag(FLAG_D, false);
        let vlo = self.read_cycle(bus, vector);
        let vhi = self.read_cycle(bus, vector.wrapping_add(1));
        self.pc = u16::from_le_bytes([vlo, vhi]);
        if !set_b {
            // Hardware NMI/IRQ did not fetch an opcode or signature byte: 2 internal cycles -> 7 total.
            self.internal_cycle();
            self.internal_cycle();
        }
    }

    pub(super) fn exec_flow_or_nop(&mut self, bus: &mut impl Bus, op: u8) {
        match op {
            // BRK: fetch opcode (done) + fetch signature byte + push PC/P + read $FFFE-$FFFF = 7 cycles.
            0x00 => {
                let _sig = self.fetch(bus);
                self.service_interrupt(bus, 0xFFFE, true);
            }
            // Conditional branches + CMOS unconditional BRA (0x80).
            0x10 | 0x30 | 0x50 | 0x70 | 0x80 | 0x90 | 0xB0 | 0xD0 | 0xF0 => {
                let rel = self.fetch(bus) as i8;
                let taken = match op {
                    0x10 => !self.flag(FLAG_N),
                    0x30 => self.flag(FLAG_N),
                    0x50 => !self.flag(FLAG_V),
                    0x70 => self.flag(FLAG_V),
                    0x80 => true,
                    0x90 => !self.flag(FLAG_C),
                    0xB0 => self.flag(FLAG_C),
                    0xD0 => !self.flag(FLAG_Z),
                    _ => self.flag(FLAG_Z),
                };
                if taken {
                    self.internal_cycle();
                    let next = self.pc;
                    let target = next.wrapping_add_signed(i16::from(rel));
                    if (next & 0xFF00) != (target & 0xFF00) {
                        self.internal_cycle();
                    }
                    self.pc = target;
                }
            }
            // JMP abs (3 cycles)
            0x4C => {
                self.pc = self.fetch_u16(bus);
            }
            // JMP (abs) (CMOS 65SC02: 6 cycles, page-boundary bug fixed)
            0x6C => {
                let ptr = self.fetch_u16(bus);
                self.internal_cycle();
                let lo = self.read_cycle(bus, ptr);
                let hi = self.read_cycle(bus, ptr.wrapping_add(1));
                self.pc = u16::from_le_bytes([lo, hi]);
            }
            // CMOS JMP (abs,X) (6 cycles)
            0x7C => {
                let base = self.fetch_u16(bus);
                self.internal_cycle();
                let ptr = base.wrapping_add(u16::from(self.x));
                let lo = self.read_cycle(bus, ptr);
                let hi = self.read_cycle(bus, ptr.wrapping_add(1));
                self.pc = u16::from_le_bytes([lo, hi]);
            }
            // JSR abs (6 cycles)
            0x20 => {
                let target = self.fetch_u16(bus);
                self.internal_cycle();
                let ret = self.pc.wrapping_sub(1);
                let [lo, hi] = ret.to_le_bytes();
                self.push(bus, hi);
                self.push(bus, lo);
                self.pc = target;
            }
            // RTS (6 cycles)
            0x60 => {
                self.internal_cycle();
                self.internal_cycle();
                let lo = self.pull(bus);
                let hi = self.pull(bus);
                self.internal_cycle();
                self.pc = u16::from_le_bytes([lo, hi]).wrapping_add(1);
            }
            // RTI (6 cycles)
            0x40 => {
                self.internal_cycle();
                self.internal_cycle();
                self.p = (self.pull(bus) & !FLAG_B) | FLAG_U;
                let lo = self.pull(bus);
                let hi = self.pull(bus);
                self.pc = u16::from_le_bytes([lo, hi]);
            }
            // Documented GTE/CMD 65SC02 undefined-opcode NOP timings (including WDC/Rockwell-only opcodes).
            0x02 | 0x22 | 0x42 | 0x62 | 0x82 | 0xC2 | 0xE2 => {
                let _ = self.fetch(bus);
            }
            0x44 => {
                let _ = self.fetch(bus);
                self.internal_cycle();
            }
            0x54 | 0xD4 | 0xF4 => {
                let _ = self.fetch(bus);
                self.internal_cycle();
                self.internal_cycle();
            }
            0x5C => {
                let _ = self.fetch_u16(bus);
                for _ in 0..5 {
                    self.internal_cycle();
                }
            }
            0xDC | 0xFC => {
                let _ = self.fetch_u16(bus);
                self.internal_cycle();
            }
            // Remaining undefined opcodes (including RMB/SMB/BBR/BBS/WAI/STP on GTE 65SC02): 1-byte, 1-cycle NOP.
            _ => {}
        }
    }
}
