//! 6502 addressing mode helpers returning `(address, page_crossed)`.

use super::bus::Bus;
use super::cpu::Cpu;

pub fn zp(cpu: &mut Cpu, bus: &mut impl Bus) -> u16 {
    u16::from(cpu.fetch(bus))
}

pub fn zpx(cpu: &mut Cpu, bus: &mut impl Bus) -> u16 {
    u16::from(cpu.fetch(bus).wrapping_add(cpu.x))
}

pub fn zpy(cpu: &mut Cpu, bus: &mut impl Bus) -> u16 {
    u16::from(cpu.fetch(bus).wrapping_add(cpu.y))
}

pub fn abs(cpu: &mut Cpu, bus: &mut impl Bus) -> u16 {
    cpu.fetch16(bus)
}

pub fn absx(cpu: &mut Cpu, bus: &mut impl Bus) -> (u16, bool) {
    let base = cpu.fetch16(bus);
    let addr = base.wrapping_add(u16::from(cpu.x));
    (addr, (base & 0xFF00) != (addr & 0xFF00))
}

pub fn absy(cpu: &mut Cpu, bus: &mut impl Bus) -> (u16, bool) {
    let base = cpu.fetch16(bus);
    let addr = base.wrapping_add(u16::from(cpu.y));
    (addr, (base & 0xFF00) != (addr & 0xFF00))
}

pub fn indx(cpu: &mut Cpu, bus: &mut impl Bus) -> u16 {
    let ptr = cpu.fetch(bus).wrapping_add(cpu.x);
    let lo = u16::from(bus.read(u16::from(ptr)));
    let hi = u16::from(bus.read(u16::from(ptr.wrapping_add(1))));
    lo | (hi << 8)
}

pub fn indy(cpu: &mut Cpu, bus: &mut impl Bus) -> (u16, bool) {
    let ptr = cpu.fetch(bus);
    let lo = u16::from(bus.read(u16::from(ptr)));
    let hi = u16::from(bus.read(u16::from(ptr.wrapping_add(1))));
    let base = lo | (hi << 8);
    let addr = base.wrapping_add(u16::from(cpu.y));
    (addr, (base & 0xFF00) != (addr & 0xFF00))
}
