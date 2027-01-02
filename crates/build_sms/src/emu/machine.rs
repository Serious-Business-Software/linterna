//! Complete Sega Master System hardware machine combining Z80 CPU, Sega Mapper, Mode-4 VDP, SN76489 PSG, and 2-player I/O ports.

use crate::emu::mapper::SegaMapper;
use crate::emu::psg::Sn76489;
use crate::emu::vdp::Mode4Vdp;
use crate::emu::z80::{Bus, Z80};
use crate::rom::verify_tmr_sega_header;
use anyhow::{Result, bail};
use sms::{ConsoleButtons, PORT_DC_IDLE, PORT_DD_IDLE, SmsPad, encode_ports};

/// Memory-mapped address in System RAM where `compile_wasm_test_rom` stores `[done_flag: u8, trap_flag: u8, result_le: [u8; 4]]`.
pub const TEST_RESULT_ADDR: u16 = 0xC030;

struct SmsBus {
    mapper: SegaMapper,
    vdp: Mode4Vdp,
    psg: Sn76489,
    port_dc: u8,
    port_dd: u8,
    scanline: u16,
}

impl Bus for SmsBus {
    fn read_mem(&mut self, addr: u16) -> u8 {
        self.mapper.read(addr)
    }

    fn write_mem(&mut self, addr: u16, val: u8) {
        self.mapper.write(addr, val);
    }

    fn read_io(&mut self, port: u8) -> u8 {
        match port {
            0x7E => (self.scanline.min(255)) as u8,
            0x7F => 0,
            0xBE => self.vdp.read_data(),
            0xBF => self.vdp.read_status(),
            0xDC | 0xC0 => self.port_dc,
            0xDD | 0xC1 => self.port_dd,
            _ => 0xFF,
        }
    }

    fn write_io(&mut self, port: u8, val: u8) {
        match port {
            0x7E | 0x7F => self.psg.write(val),
            0xBE => self.vdp.write_data(val),
            0xBF => self.vdp.write_control(val),
            _ => {}
        }
    }

    fn irq_pending(&self) -> bool {
        self.vdp.irq_asserted()
    }
}

/// Complete Sega Master System hardware emulator for deterministic verification of exported `.sms` ROMs.
pub struct SmsMachine {
    cpu: Z80,
    bus: SmsBus,
    pending_nmi: bool,
}

impl SmsMachine {
    /// Boots a `.sms` cartridge ROM after verifying its `"TMR SEGA"` BIOS header and checksum.
    pub fn from_rom(rom: Vec<u8>) -> Result<SmsMachine> {
        verify_tmr_sega_header(&rom)?;
        Ok(SmsMachine {
            cpu: Z80::new(),
            bus: SmsBus {
                mapper: SegaMapper::new(rom),
                vdp: Mode4Vdp::new(),
                psg: Sn76489::new(),
                port_dc: PORT_DC_IDLE,
                port_dd: PORT_DD_IDLE,
                scanline: 0,
            },
            pending_nmi: false,
        })
    }

    pub fn cpu(&self) -> &Z80 {
        &self.cpu
    }

    pub fn trapped(&self) -> bool {
        self.read_mem(TEST_RESULT_ADDR + 1) != 0
    }

    pub fn debug_summary(&self) -> String {
        let mem_pages = u16::from_le_bytes([self.read_mem(0xC006), self.read_mem(0xC007)]);
        let max_pages = u16::from_le_bytes([self.read_mem(0xC008), self.read_mem(0xC009)]);
        let rom_bank = self.read_mem(0xC003);
        format!(
            "PC={:#06x} SP={:#06x} IX={:#06x} IY={:#06x} trapped={} halted={} rom_bank={} mem_pages={}/{} r0={:#04x} r1={:#04x}",
            self.cpu.pc,
            self.cpu.sp,
            self.cpu.ix,
            self.cpu.iy,
            self.trapped(),
            self.cpu.halted,
            rom_bank,
            mem_pages,
            max_pages,
            self.bus.vdp.reg(0),
            self.bus.vdp.reg(1),
        )
    }

    pub fn vdp(&self) -> &Mode4Vdp {
        &self.bus.vdp
    }

    pub fn psg(&self) -> &Sn76489 {
        &self.bus.psg
    }

    pub fn mapper(&self) -> &SegaMapper {
        &self.bus.mapper
    }

    pub fn read_mem(&self, addr: u16) -> u8 {
        self.bus.mapper.read(addr)
    }

    pub fn write_mem(&mut self, addr: u16, val: u8) {
        self.bus.mapper.write(addr, val);
    }

    /// Sets Player 1 pad, Player 2 pad, and Console buttons (`0xDC` / `0xDD`), queueing a Pause NMI if `pause` is true.
    pub fn set_inputs(&mut self, p1: SmsPad, p2: SmsPad, console: ConsoleButtons) {
        let (dc, dd, nmi) = encode_ports(p1, p2, console);
        self.bus.port_dc = dc;
        self.bus.port_dd = dd;
        if nmi {
            self.pending_nmi = true;
        }
    }

    /// Queues a falling-edge Console `PAUSE` button Non-Maskable Interrupt (`0x0066`).
    pub fn trigger_pause_nmi(&mut self) {
        self.pending_nmi = true;
    }

    /// Executes up to `max_steps` Z80 instructions (stopping early if `HALT`ed with no pending IRQ/NMI).
    pub fn run_steps(&mut self, max_steps: usize) -> usize {
        let mut executed = 0;
        for _ in 0..max_steps {
            if self.pending_nmi {
                self.pending_nmi = false;
                self.cpu.trigger_nmi(&mut self.bus);
            }
            if self.cpu.halted && !self.bus.irq_pending() {
                break;
            }
            self.cpu.step(&mut self.bus);
            executed += 1;
        }
        executed
    }

    /// Runs one NTSC 60 Hz frame: active display execution until `HALT` (or frame step budget), then enters VBlank (`0x0038` IRQ) and runs VBlank + next frame prep until `HALT`!
    pub fn run_frame(&mut self) {
        self.bus.scanline = 0;
        // Run boot / active-display work up to VBlank HALT (exits immediately once HALTed).
        self.run_steps(16_000_000);
        // Enter scanline 192 VBlank: assert VDP status bit 7 and run VBlank ISR + game tick!
        self.bus.scanline = 192;
        self.bus.vdp.enter_vblank();
        self.run_steps(16_000_000);
    }

    /// Runs `count` NTSC 60 Hz frames.
    pub fn run_frames(&mut self, count: usize) {
        for _ in 0..count {
            self.run_frame();
        }
    }

    /// Runs a test harness ROM generated by `compile_wasm_test_rom` until `TEST_RESULT_ADDR` reports completion or trap.
    pub fn run_test_result(&mut self, max_steps: usize) -> Result<i32> {
        for _ in 0..max_steps {
            let done = self.read_mem(TEST_RESULT_ADDR);
            let trap = self.read_mem(TEST_RESULT_ADDR + 1);
            if trap != 0 {
                bail!(
                    "Z80 Wasm runtime trapped (code {trap:#x}) at PC={:#06x}",
                    self.cpu.pc
                );
            }
            if done != 0 {
                let b0 = self.read_mem(TEST_RESULT_ADDR + 2);
                let b1 = self.read_mem(TEST_RESULT_ADDR + 3);
                let b2 = self.read_mem(TEST_RESULT_ADDR + 4);
                let b3 = self.read_mem(TEST_RESULT_ADDR + 5);
                return Ok(i32::from_le_bytes([b0, b1, b2, b3]));
            }
            if self.cpu.halted {
                bail!(
                    "Z80 halted before writing test result at PC={:#06x}",
                    self.cpu.pc
                );
            }
            self.cpu.step(&mut self.bus);
        }
        bail!(
            "Z80 test exceeded {max_steps} steps without finishing (PC={:#06x})",
            self.cpu.pc
        )
    }

    /// Renders the current Mode-4 VDP screen to a `256 x 192` RGBA8 buffer.
    pub fn render_rgba(&self) -> Vec<u8> {
        self.bus.vdp.render_rgba()
    }
}
