//! Official 6502 load, store, transfer, stack, and status-flag instructions.

use super::addr;
use super::bus::Bus;
use super::cpu::{Cpu, flags};

fn lda(cpu: &mut Cpu, val: u8, cyc: u8) -> u8 {
    cpu.a = val;
    cpu.set_zn(val);
    cyc
}

fn ldx(cpu: &mut Cpu, val: u8, cyc: u8) -> u8 {
    cpu.x = val;
    cpu.set_zn(val);
    cyc
}

fn ldy(cpu: &mut Cpu, val: u8, cyc: u8) -> u8 {
    cpu.y = val;
    cpu.set_zn(val);
    cyc
}

/// Executes a load, store, transfer, stack, or flag opcode, returning `Some(cycles)`.
pub fn exec(cpu: &mut Cpu, bus: &mut impl Bus, op: u8) -> Option<u8> {
    let cyc = match op {
        // LDA
        0xA9 => {
            let v = cpu.fetch(bus);
            lda(cpu, v, 2)
        }
        0xA5 => {
            let a = addr::zp(cpu, bus);
            lda(cpu, bus.read(a), 3)
        }
        0xB5 => {
            let a = addr::zpx(cpu, bus);
            lda(cpu, bus.read(a), 4)
        }
        0xAD => {
            let a = addr::abs(cpu, bus);
            lda(cpu, bus.read(a), 4)
        }
        0xBD => {
            let (a, c) = addr::absx(cpu, bus);
            lda(cpu, bus.read(a), 4 + u8::from(c))
        }
        0xB9 => {
            let (a, c) = addr::absy(cpu, bus);
            lda(cpu, bus.read(a), 4 + u8::from(c))
        }
        0xA1 => {
            let a = addr::indx(cpu, bus);
            lda(cpu, bus.read(a), 6)
        }
        0xB1 => {
            let (a, c) = addr::indy(cpu, bus);
            lda(cpu, bus.read(a), 5 + u8::from(c))
        }
        // LDX
        0xA2 => {
            let v = cpu.fetch(bus);
            ldx(cpu, v, 2)
        }
        0xA6 => {
            let a = addr::zp(cpu, bus);
            ldx(cpu, bus.read(a), 3)
        }
        0xB6 => {
            let a = addr::zpy(cpu, bus);
            ldx(cpu, bus.read(a), 4)
        }
        0xAE => {
            let a = addr::abs(cpu, bus);
            ldx(cpu, bus.read(a), 4)
        }
        0xBE => {
            let (a, c) = addr::absy(cpu, bus);
            ldx(cpu, bus.read(a), 4 + u8::from(c))
        }
        // LDY
        0xA0 => {
            let v = cpu.fetch(bus);
            ldy(cpu, v, 2)
        }
        0xA4 => {
            let a = addr::zp(cpu, bus);
            ldy(cpu, bus.read(a), 3)
        }
        0xB4 => {
            let a = addr::zpx(cpu, bus);
            ldy(cpu, bus.read(a), 4)
        }
        0xAC => {
            let a = addr::abs(cpu, bus);
            ldy(cpu, bus.read(a), 4)
        }
        0xBC => {
            let (a, c) = addr::absx(cpu, bus);
            ldy(cpu, bus.read(a), 4 + u8::from(c))
        }
        // STA
        0x85 => {
            let a = addr::zp(cpu, bus);
            bus.write(a, cpu.a);
            3
        }
        0x95 => {
            let a = addr::zpx(cpu, bus);
            bus.write(a, cpu.a);
            4
        }
        0x8D => {
            let a = addr::abs(cpu, bus);
            bus.write(a, cpu.a);
            4
        }
        0x9D => {
            let (a, _) = addr::absx(cpu, bus);
            bus.write(a, cpu.a);
            5
        }
        0x99 => {
            let (a, _) = addr::absy(cpu, bus);
            bus.write(a, cpu.a);
            5
        }
        0x81 => {
            let a = addr::indx(cpu, bus);
            bus.write(a, cpu.a);
            6
        }
        0x91 => {
            let (a, _) = addr::indy(cpu, bus);
            bus.write(a, cpu.a);
            6
        }
        // STX
        0x86 => {
            let a = addr::zp(cpu, bus);
            bus.write(a, cpu.x);
            3
        }
        0x96 => {
            let a = addr::zpy(cpu, bus);
            bus.write(a, cpu.x);
            4
        }
        0x8E => {
            let a = addr::abs(cpu, bus);
            bus.write(a, cpu.x);
            4
        }
        // STY
        0x84 => {
            let a = addr::zp(cpu, bus);
            bus.write(a, cpu.y);
            3
        }
        0x94 => {
            let a = addr::zpx(cpu, bus);
            bus.write(a, cpu.y);
            4
        }
        0x8C => {
            let a = addr::abs(cpu, bus);
            bus.write(a, cpu.y);
            4
        }
        // Transfers
        0xAA => ldx(cpu, cpu.a, 2),
        0x8A => lda(cpu, cpu.x, 2),
        0xA8 => ldy(cpu, cpu.a, 2),
        0x98 => lda(cpu, cpu.y, 2),
        0xBA => ldx(cpu, cpu.sp, 2),
        0x9A => {
            cpu.sp = cpu.x;
            2
        }
        // Stack
        0x48 => {
            cpu.push(bus, cpu.a);
            3
        }
        0x68 => {
            let v = cpu.pull(bus);
            lda(cpu, v, 4)
        }
        0x08 => {
            cpu.push(bus, cpu.p | flags::BREAK | flags::UNUSED);
            3
        }
        0x28 => {
            let v = cpu.pull(bus);
            cpu.p = (v & !flags::BREAK) | flags::UNUSED;
            4
        }
        // Status flags
        0x18 => {
            cpu.set_flag(flags::CARRY, false);
            2
        }
        0x38 => {
            cpu.set_flag(flags::CARRY, true);
            2
        }
        0x58 => {
            cpu.set_flag(flags::INTERRUPT, false);
            2
        }
        0x78 => {
            cpu.set_flag(flags::INTERRUPT, true);
            2
        }
        0xB8 => {
            cpu.set_flag(flags::OVERFLOW, false);
            2
        }
        0xD8 => {
            cpu.set_flag(flags::DECIMAL, false);
            2
        }
        0xF8 => {
            cpu.set_flag(flags::DECIMAL, true);
            2
        }
        _ => return None,
    };
    Some(cyc)
}
