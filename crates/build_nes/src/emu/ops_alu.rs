//! Official Ricoh 2A03 ALU (binary-only ADC/SBC), logic, compare, shift/rotate, and inc/dec opcodes.

use super::addr;
use super::bus::Bus;
use super::cpu::{Cpu, flags};

fn read_alu(cpu: &mut Cpu, bus: &mut impl Bus, op: u8) -> (u8, u8) {
    match op & 0x1F {
        0x09 => (cpu.fetch(bus), 2),
        0x05 => {
            let a = addr::zp(cpu, bus);
            (bus.read(a), 3)
        }
        0x15 => {
            let a = addr::zpx(cpu, bus);
            (bus.read(a), 4)
        }
        0x0D => {
            let a = addr::abs(cpu, bus);
            (bus.read(a), 4)
        }
        0x1D => {
            let (a, c) = addr::absx(cpu, bus);
            (bus.read(a), 4 + u8::from(c))
        }
        0x19 => {
            let (a, c) = addr::absy(cpu, bus);
            (bus.read(a), 4 + u8::from(c))
        }
        0x01 => {
            let a = addr::indx(cpu, bus);
            (bus.read(a), 6)
        }
        0x11 => {
            let (a, c) = addr::indy(cpu, bus);
            (bus.read(a), 5 + u8::from(c))
        }
        _ => unreachable!(),
    }
}

fn adc(cpu: &mut Cpu, val: u8) {
    // Ricoh 2A03 omits BCD: ADC always runs in binary regardless of flags::DECIMAL.
    let carry = u16::from(cpu.flag(flags::CARRY));
    let sum = u16::from(cpu.a) + u16::from(val) + carry;
    let res = sum as u8;
    let overflow = (!(cpu.a ^ val) & (cpu.a ^ res) & 0x80) != 0;
    cpu.set_flag(flags::CARRY, sum > 0xFF);
    cpu.set_flag(flags::OVERFLOW, overflow);
    cpu.a = res;
    cpu.set_zn(res);
}

fn cmp(cpu: &mut Cpu, reg: u8, val: u8) {
    let diff = reg.wrapping_sub(val);
    cpu.set_flag(flags::CARRY, reg >= val);
    cpu.set_zn(diff);
}

fn rmw_addr(cpu: &mut Cpu, bus: &mut impl Bus, op: u8) -> (u16, u8) {
    match op & 0x1F {
        0x06 => (addr::zp(cpu, bus), 5),
        0x16 => (addr::zpx(cpu, bus), 6),
        0x0E => (addr::abs(cpu, bus), 6),
        0x1E => (addr::absx(cpu, bus).0, 7),
        _ => unreachable!(),
    }
}

fn asl_val(cpu: &mut Cpu, v: u8) -> u8 {
    cpu.set_flag(flags::CARRY, (v & 0x80) != 0);
    let r = v << 1;
    cpu.set_zn(r);
    r
}

fn lsr_val(cpu: &mut Cpu, v: u8) -> u8 {
    cpu.set_flag(flags::CARRY, (v & 0x01) != 0);
    let r = v >> 1;
    cpu.set_zn(r);
    r
}

fn rol_val(cpu: &mut Cpu, v: u8) -> u8 {
    let old_c = u8::from(cpu.flag(flags::CARRY));
    cpu.set_flag(flags::CARRY, (v & 0x80) != 0);
    let r = (v << 1) | old_c;
    cpu.set_zn(r);
    r
}

fn ror_val(cpu: &mut Cpu, v: u8) -> u8 {
    let old_c = u8::from(cpu.flag(flags::CARRY));
    cpu.set_flag(flags::CARRY, (v & 0x01) != 0);
    let r = (v >> 1) | (old_c << 7);
    cpu.set_zn(r);
    r
}

/// Executes an ALU, logic, compare, shift/rotate, or inc/dec opcode, returning `Some(cycles)`.
pub fn exec(cpu: &mut Cpu, bus: &mut impl Bus, op: u8) -> Option<u8> {
    // Group 1 regular ALU ops (cc == 01, excluding STA 0x80..0x9F and LDA 0xA0..0xBF)
    if (op & 0x03) == 0x01 && !matches!(op & 0xE0, 0x80 | 0xA0) {
        let (val, cyc) = read_alu(cpu, bus, op);
        match op & 0xE0 {
            0x00 => {
                cpu.a |= val;
                cpu.set_zn(cpu.a);
            }
            0x20 => {
                cpu.a &= val;
                cpu.set_zn(cpu.a);
            }
            0x40 => {
                cpu.a ^= val;
                cpu.set_zn(cpu.a);
            }
            0x60 => adc(cpu, val),
            0xC0 => cmp(cpu, cpu.a, val),
            0xE0 => adc(cpu, !val),
            _ => unreachable!(),
        }
        return Some(cyc);
    }

    let cyc = match op {
        // BIT
        0x24 | 0x2C => {
            let (a, c) = if op == 0x24 {
                (addr::zp(cpu, bus), 3)
            } else {
                (addr::abs(cpu, bus), 4)
            };
            let v = bus.read(a);
            cpu.set_flag(flags::ZERO, (cpu.a & v) == 0);
            cpu.set_flag(flags::OVERFLOW, (v & 0x40) != 0);
            cpu.set_flag(flags::NEGATIVE, (v & 0x80) != 0);
            c
        }
        // CPX
        0xE0 => {
            let v = cpu.fetch(bus);
            cmp(cpu, cpu.x, v);
            2
        }
        0xE4 => {
            let a = addr::zp(cpu, bus);
            cmp(cpu, cpu.x, bus.read(a));
            3
        }
        0xEC => {
            let a = addr::abs(cpu, bus);
            cmp(cpu, cpu.x, bus.read(a));
            4
        }
        // CPY
        0xC0 => {
            let v = cpu.fetch(bus);
            cmp(cpu, cpu.y, v);
            2
        }
        0xC4 => {
            let a = addr::zp(cpu, bus);
            cmp(cpu, cpu.y, bus.read(a));
            3
        }
        0xCC => {
            let a = addr::abs(cpu, bus);
            cmp(cpu, cpu.y, bus.read(a));
            4
        }
        // Accumulator shifts/rotates
        0x0A => {
            cpu.a = asl_val(cpu, cpu.a);
            2
        }
        0x4A => {
            cpu.a = lsr_val(cpu, cpu.a);
            2
        }
        0x2A => {
            cpu.a = rol_val(cpu, cpu.a);
            2
        }
        0x6A => {
            cpu.a = ror_val(cpu, cpu.a);
            2
        }
        // Memory RMW shifts/rotates & INC/DEC (NMOS 6502 writes unmodified value before result)
        0x06 | 0x16 | 0x0E | 0x1E => {
            let (a, c) = rmw_addr(cpu, bus, op);
            let old = bus.read(a);
            bus.write(a, old);
            let r = asl_val(cpu, old);
            bus.write(a, r);
            c
        }
        0x46 | 0x56 | 0x4E | 0x5E => {
            let (a, c) = rmw_addr(cpu, bus, op);
            let old = bus.read(a);
            bus.write(a, old);
            let r = lsr_val(cpu, old);
            bus.write(a, r);
            c
        }
        0x26 | 0x36 | 0x2E | 0x3E => {
            let (a, c) = rmw_addr(cpu, bus, op);
            let old = bus.read(a);
            bus.write(a, old);
            let r = rol_val(cpu, old);
            bus.write(a, r);
            c
        }
        0x66 | 0x76 | 0x6E | 0x7E => {
            let (a, c) = rmw_addr(cpu, bus, op);
            let old = bus.read(a);
            bus.write(a, old);
            let r = ror_val(cpu, old);
            bus.write(a, r);
            c
        }
        0xC6 | 0xD6 | 0xCE | 0xDE => {
            let (a, c) = rmw_addr(cpu, bus, op);
            let old = bus.read(a);
            bus.write(a, old);
            let r = old.wrapping_sub(1);
            bus.write(a, r);
            cpu.set_zn(r);
            c
        }
        0xE6 | 0xF6 | 0xEE | 0xFE => {
            let (a, c) = rmw_addr(cpu, bus, op);
            let old = bus.read(a);
            bus.write(a, old);
            let r = old.wrapping_add(1);
            bus.write(a, r);
            cpu.set_zn(r);
            c
        }
        // Index register inc/dec
        0xE8 => {
            cpu.x = cpu.x.wrapping_add(1);
            cpu.set_zn(cpu.x);
            2
        }
        0xCA => {
            cpu.x = cpu.x.wrapping_sub(1);
            cpu.set_zn(cpu.x);
            2
        }
        0xC8 => {
            cpu.y = cpu.y.wrapping_add(1);
            cpu.set_zn(cpu.y);
            2
        }
        0x88 => {
            cpu.y = cpu.y.wrapping_sub(1);
            cpu.set_zn(cpu.y);
            2
        }
        _ => return None,
    };
    Some(cyc)
}
