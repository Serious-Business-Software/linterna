//! Full Sega 8-bit machine (Z80A + Sega Mapper + Mode 4 VDP + SN76489 PSG + I/O) for Game Gear and Master System.

use crate::io::IoPorts;
use crate::mapper::{RamInit, SegaMapper};
use crate::psg::Psg;
use crate::vdp::{SystemKind, Vdp};
use crate::z80::{Bus, Z80};

struct MachineBus<'a> {
    kind: SystemKind,
    mapper: &'a mut SegaMapper,
    vdp: &'a mut Vdp,
    psg: &'a mut Psg,
    io: &'a mut IoPorts,
    cpu_cycle: u64,
}

impl Bus for MachineBus<'_> {
    fn read(&mut self, addr: u16) -> u8 {
        self.mapper.read(addr)
    }

    fn write(&mut self, addr: u16, val: u8) {
        self.mapper.write(addr, val);
    }

    fn io_read(&mut self, port: u8) -> u8 {
        if self.kind == SystemKind::GameGear && port <= 0x06 {
            return match port {
                0x00 => self.io.read_gg_start(),
                _ => 0xFF,
            };
        }
        match port & 0xC1 {
            0x40 => self.vdp.v_counter(),
            0x41 => self.vdp.h_counter(),
            0x80 => self.vdp.read_data(self.cpu_cycle),
            0x81 => self.vdp.read_status(),
            0xC0 => self.io.read_dc(),
            0xC1 => self.io.read_dd(),
            _ => 0xFF,
        }
    }

    fn io_write(&mut self, port: u8, val: u8) {
        if self.kind == SystemKind::GameGear && port <= 0x06 {
            if port == 0x06 {
                self.psg.write_stereo(val);
            }
            return;
        }
        match port & 0xC1 {
            0x40 | 0x41 => self.psg.write(val),
            0x80 => self.vdp.write_data(val, self.cpu_cycle),
            0x81 => self.vdp.write_control(val),
            _ => {}
        }
    }
}

/// Complete Sega 8-bit console instance configured for either `SystemKind::GameGear` or `SystemKind::MasterSystem`.
#[derive(Clone, Debug)]
pub struct Machine {
    kind: SystemKind,
    cpu: Z80,
    mapper: SegaMapper,
    vdp: Vdp,
    psg: Psg,
    io: IoPorts,
}

impl Machine {
    pub fn new(kind: SystemKind, rom: Vec<u8>, init: RamInit) -> Self {
        Self {
            kind,
            cpu: Z80::new(),
            mapper: SegaMapper::new(rom, init),
            vdp: Vdp::new(kind, init),
            psg: Psg::new(),
            io: IoPorts::new(),
        }
    }

    pub fn kind(&self) -> SystemKind {
        self.kind
    }
    pub fn cpu(&self) -> &Z80 {
        &self.cpu
    }
    pub fn cpu_mut(&mut self) -> &mut Z80 {
        &mut self.cpu
    }
    pub fn mapper(&self) -> &SegaMapper {
        &self.mapper
    }
    pub fn mapper_mut(&mut self) -> &mut SegaMapper {
        &mut self.mapper
    }
    pub fn vdp(&self) -> &Vdp {
        &self.vdp
    }
    pub fn vdp_mut(&mut self) -> &mut Vdp {
        &mut self.vdp
    }
    pub fn psg(&self) -> &Psg {
        &self.psg
    }
    pub fn io(&self) -> &IoPorts {
        &self.io
    }
    pub fn io_mut(&mut self) -> &mut IoPorts {
        &mut self.io
    }

    /// Executes one Z80A instruction, advances VDP and PSG by its exact T-states, and services pending IRQs/NMIs.
    pub fn step(&mut self) -> (u32, bool) {
        let start_cycle = self.cpu.cycles;
        let mut t = {
            let mut bus = MachineBus {
                kind: self.kind,
                mapper: &mut self.mapper,
                vdp: &mut self.vdp,
                psg: &mut self.psg,
                io: &mut self.io,
                cpu_cycle: start_cycle,
            };
            self.cpu.step(&mut bus)
        };
        let mut frame_done = self.vdp.tick(u64::from(t));
        self.psg.tick(u64::from(t));

        if self.kind == SystemKind::MasterSystem && self.io.sms_pause_nmi {
            self.io.sms_pause_nmi = false;
            let mut bus = MachineBus {
                kind: self.kind,
                mapper: &mut self.mapper,
                vdp: &mut self.vdp,
                psg: &mut self.psg,
                io: &mut self.io,
                cpu_cycle: self.cpu.cycles,
            };
            let nmi_t = self.cpu.nmi(&mut bus);
            frame_done |= self.vdp.tick(u64::from(nmi_t));
            self.psg.tick(u64::from(nmi_t));
            t += nmi_t;
        } else if self.vdp.irq_pending() && self.cpu.iff1 && !self.cpu.ei_delay {
            let mut bus = MachineBus {
                kind: self.kind,
                mapper: &mut self.mapper,
                vdp: &mut self.vdp,
                psg: &mut self.psg,
                io: &mut self.io,
                cpu_cycle: self.cpu.cycles,
            };
            let irq_t = self.cpu.irq(&mut bus);
            frame_done |= self.vdp.tick(u64::from(irq_t));
            self.psg.tick(u64::from(irq_t));
            t += irq_t;
        }
        (t, frame_done)
    }

    /// Runs until the VDP completes one full 262-scanline frame and returns the T-states elapsed.
    pub fn run_frame(&mut self) -> u64 {
        let mut elapsed = 0u64;
        loop {
            let (t, done) = self.step();
            elapsed += u64::from(t);
            if done {
                return elapsed;
            }
        }
    }
}
