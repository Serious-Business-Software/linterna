//! Official 6502 branches, jumps, subroutine calls, and BRK/RTI/NMI/IRQ vectors.

use super::bus::Bus;
use super::cpu::{Cpu, flags};

fn branch(cpu: &mut Cpu, bus: &mut impl Bus, cond: bool) -> u8 {
    let offset = cpu.fetch(bus) as i8;
    if !cond {
        return 2;
    }
    let old_pc = cpu.pc;
    cpu.pc = old_pc.wrapping_add_signed(i16::from(offset));
    if (old_pc & 0xFF00) != (cpu.pc & 0xFF00) {
        4
    } else {
        3
    }
}

/// Executes a hardware interrupt sequence (`NMI` or `IRQ`) without setting `flags::BREAK`.
pub fn service_interrupt(cpu: &mut Cpu, bus: &mut impl Bus, vector: u16) -> u8 {
    cpu.push16(bus, cpu.pc);
    cpu.push(bus, (cpu.p & !flags::BREAK) | flags::UNUSED);
    cpu.set_flag(flags::INTERRUPT, true);
    cpu.pc = cpu.read16(bus, vector);
    cpu.cycles = cpu.cycles.wrapping_add(7);
    7
}

/// Executes a branch, jump, `JSR`/`RTS`, or `BRK`/`RTI` opcode, returning `Some(cycles)`.
pub fn exec(cpu: &mut Cpu, bus: &mut impl Bus, op: u8) -> Option<u8> {
    let cyc = match op {
        // Conditional branches
        0x10 => branch(cpu, bus, !cpu.flag(flags::NEGATIVE)), // BPL
        0x30 => branch(cpu, bus, cpu.flag(flags::NEGATIVE)),  // BMI
        0x50 => branch(cpu, bus, !cpu.flag(flags::OVERFLOW)), // BVC
        0x70 => branch(cpu, bus, cpu.flag(flags::OVERFLOW)),  // BVS
        0x90 => branch(cpu, bus, !cpu.flag(flags::CARRY)),    // BCC
        0xB0 => branch(cpu, bus, cpu.flag(flags::CARRY)),     // BCS
        0xD0 => branch(cpu, bus, !cpu.flag(flags::ZERO)),     // BNE
        0xF0 => branch(cpu, bus, cpu.flag(flags::ZERO)),      // BEQ
        // JMP absolute
        0x4C => {
            cpu.pc = cpu.fetch16(bus);
            3
        }
        // JMP indirect (NMOS 6502 page-boundary wrap bug: $xxFF reads high byte from $xx00)
        0x6C => {
            let ptr = cpu.fetch16(bus);
            let lo = u16::from(bus.read(ptr));
            let hi_addr = (ptr & 0xFF00) | u16::from((ptr as u8).wrapping_add(1));
            let hi = u16::from(bus.read(hi_addr));
            cpu.pc = lo | (hi << 8);
            5
        }
        // JSR / RTS (real 6502 fetches target lo, pushes return PC pointing at hi, then fetches hi)
        0x20 => {
            let lo = u16::from(cpu.fetch(bus));
            let ret = cpu.pc;
            cpu.push16(bus, ret);
            let hi = u16::from(cpu.fetch(bus));
            cpu.pc = lo | (hi << 8);
            6
        }
        0x60 => {
            let ret = cpu.pull16(bus);
            cpu.pc = ret.wrapping_add(1);
            6
        }
        // BRK: skips padding byte, pushes PC and P|B|U, sets I, jumps to $FFFE/$FFFF
        0x00 => {
            let _pad = cpu.fetch(bus);
            cpu.push16(bus, cpu.pc);
            cpu.push(bus, cpu.p | flags::BREAK | flags::UNUSED);
            cpu.set_flag(flags::INTERRUPT, true);
            cpu.pc = cpu.read16(bus, 0xFFFE);
            7
        }
        // RTI: restores P (without B, with U set) and PC
        0x40 => {
            let p = cpu.pull(bus);
            cpu.p = (p & !flags::BREAK) | flags::UNUSED;
            cpu.pc = cpu.pull16(bus);
            6
        }
        _ => return None,
    };
    Some(cyc)
}
