//! Emulates the parts of a Game Boy that an exported cartridge uses, to test one without a console: the SM83
//! processor with its cycle counts, MBC5 banking, the timing of the screen, the joypad and the sound registers.
//!
//! While a line is drawn, writes to video memory and sprite memory are lost, as on the console, and reads give 0xFF.
//! Clocks advance after each instruction, so an access can be judged up to 20 cycles early. Not emulated: the timer, sprite fetch timing
//! within a line, the bus being busy during OAM DMA, Game Boy Color mode, and sound beyond which channels started.

use crate::header::{RAM_BANK_BYTES, ram_bytes, verify_header};
use anyhow::{Result, bail, ensure};
use gameboy::apu::{ApuState, TRIGGER_NOISE, TRIGGER_PULSE1, TRIGGER_PULSE2, TRIGGER_WAVE};
use gameboy::keys;
use gameboy::ppu::{
    BG_MAP_LEN, MAX_OAM_SPRITES, MAX_VRAM_TILES, OamSprite, PaletteKind, PpuState, TILE_BYTES,
    Tile2bpp, render_rgba,
};

const T_CYCLES_PER_SCANLINE: u32 = 456;
const TOTAL_SCANLINES: u8 = 154;
const VBLANK_START_LINE: u8 = 144;
/// Where the PPU starts to read video memory in each visible line.
const DRAWING_START: u32 = 80;
/// Where it has finished at the latest. It can take 172 to 289 cycles; code has to work with the longest.
const DRAWING_END: u32 = DRAWING_START + 289;
pub const T_CYCLES_PER_FRAME: u32 = T_CYCLES_PER_SCANLINE * (TOTAL_SCANLINES as u32);

const FLAG_Z: u8 = 0x80;
const FLAG_N: u8 = 0x40;
const FLAG_H: u8 = 0x20;
const FLAG_C: u8 = 0x10;

/// Full DMG + MBC5 hardware machine state.
pub struct GameboyEmulator {
    rom: Vec<u8>,
    rom_banks: usize,
    vram: [u8; 0x2000],
    sram: Vec<u8>,
    wram: [u8; 0x2000],
    oam: [u8; 0xA0],
    io: [u8; 0x80],
    hram: [u8; 0x7F],
    ie: u8,

    // MBC5 state
    mbc_ram_enabled: bool,
    mbc_rom_bank: usize,
    mbc_ram_bank: usize,

    // SM83 CPU registers (post-DMG boot ROM power-on values at PC = 0x0100)
    pub a: u8,
    pub f: u8,
    pub b: u8,
    pub c: u8,
    pub d: u8,
    pub e: u8,
    pub h: u8,
    pub l: u8,
    pub sp: u16,
    pub pc: u16,
    pub ime: bool,
    ime_pending: bool,
    pub halted: bool,

    // Timing & peripherals
    buttons_held: u8,
    scanline_cycles: u32,
    div_cycles: u32,
    pub total_cycles: u64,
    pub frames_completed: u64,
    pub game_frames_completed: u64,
    apu_triggers_since_reset: u8,
    lost_video_writes: u64,
    vram_writes: u64,
    vram_writes_outside_vblank: u64,
    lcd_stopped_while_drawing: bool,
}

impl GameboyEmulator {
    /// Validates the `.gb` cartridge header and boots at `PC = 0x0100` (post-DMG boot ROM state).
    pub fn from_rom(rom: Vec<u8>) -> Result<GameboyEmulator> {
        verify_header(&rom)?;
        let rom_banks = rom.len() / 0x4000;
        let sram_bytes = ram_bytes(rom[0x0149]);
        ensure!(
            sram_bytes > 0,
            "the header declares no cartridge RAM (code 0x{:02X})",
            rom[0x0149]
        );
        let mut io = [0u8; 0x80];
        io[0x00] = 0xCF; // JOYP
        io[0x40] = 0x91; // LCDC post-boot
        io[0x47] = 0xFC; // BGP post-boot
        io[0x48] = 0xFF; // OBP0
        io[0x49] = 0xFF; // OBP1

        Ok(GameboyEmulator {
            rom,
            rom_banks,
            vram: [0u8; 0x2000],
            sram: vec![0u8; sram_bytes],
            wram: [0u8; 0x2000],
            oam: [0u8; 0xA0],
            io,
            hram: [0u8; 0x7F],
            ie: 0,
            mbc_ram_enabled: false,
            mbc_rom_bank: 1,
            mbc_ram_bank: 0,
            a: 0x01,
            f: 0xB0,
            b: 0x00,
            c: 0x13,
            d: 0x00,
            e: 0xD8,
            h: 0x01,
            l: 0x4D,
            sp: 0xFFFE,
            pc: 0x0100,
            ime: false,
            ime_pending: false,
            halted: false,
            buttons_held: 0,
            scanline_cycles: 0,
            div_cycles: 0,
            total_cycles: 0,
            frames_completed: 0,
            game_frames_completed: 0,
            apu_triggers_since_reset: 0,
            lost_video_writes: 0,
            vram_writes: 0,
            vram_writes_outside_vblank: 0,
            lcd_stopped_while_drawing: false,
        })
    }

    /// Switches the console off and on again. The battery keeps the cartridge RAM. All other memory holds noise, as
    /// after a real start.
    pub fn power_cycle(&mut self) -> Result<()> {
        let mut next = GameboyEmulator::from_rom(core::mem::take(&mut self.rom))?;
        next.sram = core::mem::take(&mut self.sram);
        let noise = |i: usize| (i * 167 + i / 256 + 91) as u8;
        next.wram = core::array::from_fn(noise);
        next.hram = core::array::from_fn(noise);
        next.vram = core::array::from_fn(noise);
        next.oam = core::array::from_fn(noise);
        *self = next;
        Ok(())
    }

    /// Sets currently held Game Boy buttons (`gameboy::keys::*`).
    pub fn set_buttons(&mut self, held: u8) {
        let newly_pressed = held & !self.buttons_held;
        self.buttons_held = held;
        if newly_pressed != 0 {
            self.io[0x0F] |= 0x10; // Joypad IF bit 4
        }
    }

    pub fn read_wram(&self, offset: usize) -> u8 {
        self.wram[offset & 0x1FFF]
    }

    pub fn read_sram(&self, bank: usize, offset: usize) -> u8 {
        self.sram[bank * RAM_BANK_BYTES + (offset & 0x1FFF)]
    }

    /// All the RAM that the cartridge's header declares.
    pub fn sram(&self) -> &[u8] {
        &self.sram
    }

    /// Where `addr` in `0xA000..0xC000` is in the RAM. A bank that the cartridge does not have is one that it has.
    fn sram_index(&self, addr: u16) -> usize {
        (self.mbc_ram_bank * RAM_BANK_BYTES + usize::from(addr - 0xA000)) % self.sram.len()
    }

    pub fn vram_byte(&self, offset: usize) -> u8 {
        self.vram[offset & 0x1FFF]
    }

    pub fn oam_byte(&self, offset: usize) -> u8 {
        self.oam[offset]
    }

    pub fn io_byte(&self, reg_offset: u8) -> u8 {
        self.io[usize::from(reg_offset & 0x7F)]
    }

    pub fn take_apu_triggers(&mut self) -> u8 {
        core::mem::take(&mut self.apu_triggers_since_reset)
    }

    /// Writes to video or sprite memory that were lost because the PPU was using it.
    pub fn lost_video_writes(&self) -> u64 {
        self.lost_video_writes
    }

    /// All writes to video memory.
    pub fn vram_writes(&self) -> u64 {
        self.vram_writes
    }

    /// Writes to video memory between the first and the last visible line, lost or not.
    pub fn vram_writes_outside_vblank(&self) -> u64 {
        self.vram_writes_outside_vblank
    }

    /// What the PPU is doing, as the low bits of `STAT`: 0 after a line, 1 in VBlank, 2 finding the sprites of a
    /// line, 3 drawing it.
    fn ppu_mode(&self) -> u8 {
        if (self.io[0x40] & 0x80) == 0 {
            0
        } else if self.io[0x44] >= VBLANK_START_LINE {
            1
        } else if self.scanline_cycles < DRAWING_START {
            2
        } else if self.scanline_cycles < DRAWING_END {
            3
        } else {
            0
        }
    }

    /// Steps the DMG hardware across `frames` complete 70,224-T-cycle LCD frames.
    pub fn run_frames(&mut self, frames: u32) -> Result<()> {
        let target = self.frames_completed + u64::from(frames);
        let max_steps = 120_000_000 + u64::from(frames) * 15_000_000;
        let mut steps = 0u64;
        while self.frames_completed < target {
            self.step()?;
            steps += 1;
            if steps > max_steps {
                self.bail_step_budget(max_steps)?;
            }
        }
        Ok(())
    }

    /// Runs `frames` passes of the cartridge's game loop (the kernel marks each with `LD B, B`) and returns how many
    /// cycles they took. Fails when that is longer than the screen needs for `max_lcd_frames` pictures, so a test
    /// says how slow a game may be.
    pub fn run_game_frames(&mut self, frames: u32, max_lcd_frames: u32) -> Result<u64> {
        let target = self.game_frames_completed + u64::from(frames);
        let start = self.total_cycles;
        let limit = u64::from(max_lcd_frames) * u64::from(T_CYCLES_PER_FRAME);
        while self.game_frames_completed < target {
            self.step()?;
            if self.total_cycles - start > limit {
                bail!(
                    "{} of {frames} game frames took longer than {max_lcd_frames} LCD frames (PC=0x{:04X}, bank={}, LY={})",
                    target - self.game_frames_completed,
                    self.pc,
                    self.mbc_rom_bank,
                    self.io[0x44],
                );
            }
        }
        Ok(self.total_cycles - start)
    }

    fn bail_step_budget(&self, max_steps: u64) -> Result<()> {
        let wlp = u16::from_le_bytes([self.hram[0x0E], self.hram[0x0F]]);
        let wsp = u16::from_le_bytes([self.hram[0x10], self.hram[0x11]]);
        bail!(
            "SM83 emulator exceeded step budget ({max_steps}) at PC=0x{:04X} (SP=0x{:04X}, bank={}, WLP=0x{wlp:04X}, WSP=0x{wsp:04X}, halted={}, ime={}, LCDC=0x{:02X}, LY={}, frames={}, game_frames={})",
            self.pc,
            self.sp,
            self.mbc_rom_bank,
            self.halted,
            self.ime,
            self.io[0x40],
            self.io[0x44],
            self.frames_completed,
            self.game_frames_completed,
        )
    }

    /// Steps the CPU until `PC` reaches `stop_pc` (used for unit-testing compiled functions).
    pub fn run_until_pc(&mut self, stop_pc: u16, max_instructions: u64) -> Result<()> {
        for _ in 0..max_instructions {
            if self.pc == stop_pc {
                return Ok(());
            }
            self.step()?;
        }
        bail!(
            "SM83 emulator did not reach 0x{stop_pc:04X} within {max_instructions} steps (stopped at 0x{:04X})",
            self.pc
        )
    }

    /// Snapshots live hardware VRAM, OAM, and palette/scroll/APU registers as a [`PpuState`].
    pub fn snapshot_ppu(&self) -> PpuState {
        let mut bg_map = [0u8; BG_MAP_LEN];
        let map_base = if (self.io[0x40] & 0x08) != 0 {
            0x1C00
        } else {
            0x1800
        };
        bg_map.copy_from_slice(&self.vram[map_base..map_base + BG_MAP_LEN]);

        let mut oam = [OamSprite::default(); MAX_OAM_SPRITES];
        for (i, sp) in oam.iter_mut().enumerate() {
            let b = i * 4;
            *sp = OamSprite {
                y: self.oam[b],
                x: self.oam[b + 1],
                tile: self.oam[b + 2],
                flags: self.oam[b + 3],
            };
        }

        let mut ppu = PpuState::new();
        ppu.lcdc = self.io[0x40];
        ppu.scy = self.io[0x42];
        ppu.scx = self.io[0x43];
        ppu.bgp = self.io[0x47];
        ppu.obp0 = self.io[0x48];
        ppu.obp1 = self.io[0x49];
        ppu.wy = self.io[0x4A];
        ppu.wx = self.io[0x4B];
        ppu.bg_map = bg_map;
        ppu.oam = oam;
        ppu.apu = ApuState {
            triggered: self.apu_triggers_since_reset,
            nr10: self.io[0x10],
            nr11: self.io[0x11],
            nr12: self.io[0x12],
            nr13: self.io[0x13],
            nr14: self.io[0x14],
            nr21: self.io[0x16],
            nr22: self.io[0x17],
            nr23: self.io[0x18],
            nr24: self.io[0x19],
            nr30: self.io[0x1A],
            nr31: self.io[0x1B],
            nr32: self.io[0x1C],
            nr33: self.io[0x1D],
            nr34: self.io[0x1E],
            nr41: self.io[0x20],
            nr42: self.io[0x21],
            nr43: self.io[0x22],
            nr44: self.io[0x23],
        };

        // Reconstruct VRAM $8000..$8FFF tile bank via ABI roundtrip so all 256 hardware tiles render.
        let mut wire = vec![0u8; gameboy::ppu::ABI_BYTES];
        ppu.write_abi(&mut wire);
        wire[12..14].copy_from_slice(&(MAX_VRAM_TILES as u16).to_le_bytes());
        for i in 0..MAX_VRAM_TILES {
            let vram_off = i * TILE_BYTES;
            let abi_off = gameboy::ppu::ABI_OFFSET_TILES + i * TILE_BYTES;
            let tile = Tile2bpp(
                self.vram[vram_off..vram_off + TILE_BYTES]
                    .try_into()
                    .unwrap(),
            );
            wire[abi_off..abi_off + TILE_BYTES].copy_from_slice(tile.as_bytes());
        }
        PpuState::read_abi(&wire).unwrap_or(ppu)
    }

    /// Renders the live emulated DMG LCD screen into a `160 x 144` RGBA byte buffer.
    pub fn render_rgba(&self, palette: PaletteKind) -> Vec<u8> {
        render_rgba(&self.snapshot_ppu(), palette)
    }

    pub fn read8(&self, addr: u16) -> u8 {
        match addr {
            0x0000..=0x3FFF => self.rom[usize::from(addr)],
            0x4000..=0x7FFF => {
                let bank = self.mbc_rom_bank % self.rom_banks.max(1);
                self.rom[bank * 0x4000 + usize::from(addr - 0x4000)]
            }
            0x8000..=0x9FFF if self.ppu_mode() == 3 => 0xFF,
            0x8000..=0x9FFF => self.vram[usize::from(addr - 0x8000)],
            0xA000..=0xBFFF => {
                if self.mbc_ram_enabled {
                    self.sram[self.sram_index(addr)]
                } else {
                    0xFF
                }
            }
            0xC000..=0xDFFF => self.wram[usize::from(addr - 0xC000)],
            0xE000..=0xFDFF => self.wram[usize::from(addr - 0xE000)],
            0xFE00..=0xFE9F if self.ppu_mode() >= 2 => 0xFF,
            0xFE00..=0xFE9F => self.oam[usize::from(addr - 0xFE00)],
            0xFEA0..=0xFEFF => 0xFF,
            0xFF00 => self.read_joyp(),
            0xFF41 => 0x80 | (self.io[0x41] & 0x7C) | self.ppu_mode(),
            0xFF01..=0xFF7F => self.io[usize::from(addr - 0xFF00)],
            0xFF80..=0xFFFE => self.hram[usize::from(addr - 0xFF80)],
            0xFFFF => self.ie,
        }
    }

    pub fn write8(&mut self, addr: u16, val: u8) {
        match addr {
            0x0000..=0x1FFF => {
                self.mbc_ram_enabled = (val & 0x0F) == 0x0A;
            }
            0x2000..=0x2FFF => {
                self.mbc_rom_bank = (self.mbc_rom_bank & 0x100) | usize::from(val);
            }
            0x3000..=0x3FFF => {
                self.mbc_rom_bank = (self.mbc_rom_bank & 0x0FF) | (usize::from(val & 1) << 8);
            }
            0x4000..=0x5FFF => {
                self.mbc_ram_bank = usize::from(val & 0x0F);
            }
            0x6000..=0x7FFF => {}
            0x8000..=0x9FFF => {
                let mode = self.ppu_mode();
                self.vram_writes += 1;
                if (self.io[0x40] & 0x80) != 0 && mode != 1 {
                    self.vram_writes_outside_vblank += 1;
                }
                if mode == 3 {
                    self.lost_video_writes += 1;
                } else {
                    self.vram[usize::from(addr - 0x8000)] = val;
                }
            }
            0xA000..=0xBFFF => {
                if self.mbc_ram_enabled {
                    let index = self.sram_index(addr);
                    self.sram[index] = val;
                }
            }
            0xC000..=0xDFFF => {
                self.wram[usize::from(addr - 0xC000)] = val;
            }
            0xE000..=0xFDFF => {
                self.wram[usize::from(addr - 0xE000)] = val;
            }
            0xFE00..=0xFE9F => {
                if self.ppu_mode() >= 2 {
                    self.lost_video_writes += 1;
                } else {
                    self.oam[usize::from(addr - 0xFE00)] = val;
                }
            }
            0xFEA0..=0xFEFF => {}
            0xFF00 => {
                self.io[0x00] = (self.io[0x00] & 0xCF) | (val & 0x30);
            }
            0xFF04 => {
                self.io[0x04] = 0;
            }
            0xFF40 => {
                let stops = (self.io[0x40] & 0x80) != 0 && (val & 0x80) == 0;
                self.lcd_stopped_while_drawing |= stops && self.ppu_mode() != 1;
                self.io[0x40] = val;
            }
            0xFF46 => {
                // OAM DMA transfer: copies 160 bytes from `(val << 8)..+0xA0` into `0xFE00..0xFE9F`.
                self.io[0x46] = val;
                let base = u16::from(val) << 8;
                for i in 0..0xA0u16 {
                    self.oam[usize::from(i)] = self.read8(base.wrapping_add(i));
                }
            }
            0xFF14 => {
                self.io[0x14] = val;
                if (val & 0x80) != 0 {
                    self.apu_triggers_since_reset |= TRIGGER_PULSE1;
                }
            }
            0xFF19 => {
                self.io[0x19] = val;
                if (val & 0x80) != 0 {
                    self.apu_triggers_since_reset |= TRIGGER_PULSE2;
                }
            }
            0xFF1E => {
                self.io[0x1E] = val;
                if (val & 0x80) != 0 {
                    self.apu_triggers_since_reset |= TRIGGER_WAVE;
                }
            }
            0xFF23 => {
                self.io[0x23] = val;
                if (val & 0x80) != 0 {
                    self.apu_triggers_since_reset |= TRIGGER_NOISE;
                }
            }
            0xFF01..=0xFF7F => {
                self.io[usize::from(addr - 0xFF00)] = val;
            }
            0xFF80..=0xFFFE => {
                self.hram[usize::from(addr - 0xFF80)] = val;
            }
            0xFFFF => {
                self.ie = val;
            }
        }
    }

    fn read_joyp(&self) -> u8 {
        let sel = self.io[0x00] & 0x30;
        let mut low = 0x0Fu8;
        // Bit 4 == 0 selects D-pad (Right=0, Left=1, Up=2, Down=3 active low)
        if (sel & 0x10) == 0 {
            if (self.buttons_held & keys::RIGHT) != 0 {
                low &= !0x01;
            }
            if (self.buttons_held & keys::LEFT) != 0 {
                low &= !0x02;
            }
            if (self.buttons_held & keys::UP) != 0 {
                low &= !0x04;
            }
            if (self.buttons_held & keys::DOWN) != 0 {
                low &= !0x08;
            }
        }
        // Bit 5 == 0 selects Buttons (A=0, B=1, Select=2, Start=3 active low)
        if (sel & 0x20) == 0 {
            if (self.buttons_held & keys::A) != 0 {
                low &= !0x01;
            }
            if (self.buttons_held & keys::B) != 0 {
                low &= !0x02;
            }
            if (self.buttons_held & keys::SELECT) != 0 {
                low &= !0x04;
            }
            if (self.buttons_held & keys::START) != 0 {
                low &= !0x08;
            }
        }
        0xC0 | sel | low
    }

    const fn bc(&self) -> u16 {
        u16::from_be_bytes([self.b, self.c])
    }
    fn set_bc(&mut self, v: u16) {
        [self.b, self.c] = v.to_be_bytes();
    }
    const fn de(&self) -> u16 {
        u16::from_be_bytes([self.d, self.e])
    }
    fn set_de(&mut self, v: u16) {
        [self.d, self.e] = v.to_be_bytes();
    }
    const fn hl(&self) -> u16 {
        u16::from_be_bytes([self.h, self.l])
    }
    fn set_hl(&mut self, v: u16) {
        [self.h, self.l] = v.to_be_bytes();
    }
    const fn af(&self) -> u16 {
        u16::from_be_bytes([self.a, self.f & 0xF0])
    }
    fn set_af(&mut self, v: u16) {
        let [hi, lo] = v.to_be_bytes();
        self.a = hi;
        self.f = lo & 0xF0;
    }

    fn fetch8(&mut self) -> u8 {
        let v = self.read8(self.pc);
        self.pc = self.pc.wrapping_add(1);
        v
    }

    fn fetch16(&mut self) -> u16 {
        let lo = self.fetch8();
        let hi = self.fetch8();
        u16::from_le_bytes([lo, hi])
    }

    fn push16(&mut self, v: u16) {
        let [lo, hi] = v.to_le_bytes();
        self.sp = self.sp.wrapping_sub(1);
        self.write8(self.sp, hi);
        self.sp = self.sp.wrapping_sub(1);
        self.write8(self.sp, lo);
    }

    fn pop16(&mut self) -> u16 {
        let lo = self.read8(self.sp);
        self.sp = self.sp.wrapping_add(1);
        let hi = self.read8(self.sp);
        self.sp = self.sp.wrapping_add(1);
        u16::from_le_bytes([lo, hi])
    }

    fn get_reg_idx(&self, idx: u8) -> u8 {
        match idx & 7 {
            0 => self.b,
            1 => self.c,
            2 => self.d,
            3 => self.e,
            4 => self.h,
            5 => self.l,
            6 => self.read8(self.hl()),
            _ => self.a,
        }
    }

    fn set_reg_idx(&mut self, idx: u8, val: u8) {
        match idx & 7 {
            0 => self.b = val,
            1 => self.c = val,
            2 => self.d = val,
            3 => self.e = val,
            4 => self.h = val,
            5 => self.l = val,
            6 => self.write8(self.hl(), val),
            _ => self.a = val,
        }
    }

    const fn cond_matches(&self, cc: u8) -> bool {
        match cc & 3 {
            0 => (self.f & FLAG_Z) == 0,
            1 => (self.f & FLAG_Z) != 0,
            2 => (self.f & FLAG_C) == 0,
            _ => (self.f & FLAG_C) != 0,
        }
    }

    /// Executes one SM83 instruction or HALT cycle and advances PPU/Timer clocks.
    pub fn step(&mut self) -> Result<u32> {
        // Check pending interrupts
        let pending = self.ie & self.io[0x0F] & 0x1F;
        if pending != 0 {
            self.halted = false;
            if self.ime {
                self.ime = false;
                self.ime_pending = false;
                let bit = pending.trailing_zeros() as u8;
                self.io[0x0F] &= !(1 << bit);
                let vector = 0x0040 + u16::from(bit) * 8;
                self.push16(self.pc);
                self.pc = vector;
                self.advance_clocks(20);
                return Ok(20);
            }
        }

        if self.ime_pending {
            self.ime = true;
            self.ime_pending = false;
        }

        if self.halted {
            self.advance_clocks(4);
            return Ok(4);
        }

        let op = self.fetch8();
        let cycles = self.exec_opcode(op)?;
        ensure!(
            !self.lcd_stopped_while_drawing,
            "the LCD was switched off outside VBlank near PC=0x{:04X}, which can damage a console",
            self.pc
        );
        self.advance_clocks(cycles);
        Ok(cycles)
    }

    fn advance_clocks(&mut self, t_cycles: u32) {
        self.total_cycles = self.total_cycles.wrapping_add(u64::from(t_cycles));
        self.div_cycles += t_cycles;
        while self.div_cycles >= 256 {
            self.div_cycles -= 256;
            self.io[0x04] = self.io[0x04].wrapping_add(1);
        }

        if (self.io[0x40] & 0x80) == 0 {
            self.io[0x44] = 0;
            self.scanline_cycles = 0;
            // Even while LCD is temporarily off during boot init, ensure `frames_completed` doesn't stall forever if someone polls nothing; actual frame count tracks VBlank transitions once LCD turns on.
            return;
        }

        self.scanline_cycles += t_cycles;
        while self.scanline_cycles >= T_CYCLES_PER_SCANLINE {
            self.scanline_cycles -= T_CYCLES_PER_SCANLINE;
            let next_ly = self.io[0x44].wrapping_add(1);
            if next_ly == VBLANK_START_LINE {
                self.io[0x44] = next_ly;
                self.io[0x0F] |= 0x01; // Request VBlank interrupt (`IF` bit 0)
                self.frames_completed += 1;
            } else if next_ly >= TOTAL_SCANLINES {
                self.io[0x44] = 0;
            } else {
                self.io[0x44] = next_ly;
            }
            if self.io[0x44] == self.io[0x45] {
                self.io[0x41] |= 0x04;
                if (self.io[0x41] & 0x40) != 0 {
                    self.io[0x0F] |= 0x02;
                }
            } else {
                self.io[0x41] &= !0x04;
            }
        }
    }

    fn alu_add(&mut self, val: u8, carry: bool) {
        let c = u8::from(carry && (self.f & FLAG_C) != 0);
        let a = self.a;
        let res16 = u16::from(a) + u16::from(val) + u16::from(c);
        let res = res16 as u8;
        let h = ((a & 0x0F) + (val & 0x0F) + c) > 0x0F;
        self.a = res;
        self.f = (if res == 0 { FLAG_Z } else { 0 })
            | (if h { FLAG_H } else { 0 })
            | (if res16 > 0xFF { FLAG_C } else { 0 });
    }

    fn alu_sub(&mut self, val: u8, carry: bool) {
        let c = u8::from(carry && (self.f & FLAG_C) != 0);
        let a = self.a;
        let sub16 = u16::from(val) + u16::from(c);
        let res = a.wrapping_sub(val).wrapping_sub(c);
        let h = (a & 0x0F) < ((val & 0x0F) + c);
        self.a = res;
        self.f = FLAG_N
            | (if res == 0 { FLAG_Z } else { 0 })
            | (if h { FLAG_H } else { 0 })
            | (if u16::from(a) < sub16 { FLAG_C } else { 0 });
    }

    fn alu_and(&mut self, val: u8) {
        self.a &= val;
        self.f = (if self.a == 0 { FLAG_Z } else { 0 }) | FLAG_H;
    }

    fn alu_xor(&mut self, val: u8) {
        self.a ^= val;
        self.f = if self.a == 0 { FLAG_Z } else { 0 };
    }

    fn alu_or(&mut self, val: u8) {
        self.a |= val;
        self.f = if self.a == 0 { FLAG_Z } else { 0 };
    }

    fn alu_cp(&mut self, val: u8) {
        let saved = self.a;
        self.alu_sub(val, false);
        self.a = saved;
    }

    fn exec_opcode(&mut self, op: u8) -> Result<u32> {
        let cycles = match op {
            0x00 => 4, // NOP
            0x10 => {
                let _ = self.fetch8();
                4 // STOP
            }
            0x76 => {
                self.halted = true;
                4
            }
            0xF3 => {
                self.ime = false;
                self.ime_pending = false;
                4
            }
            0xFB => {
                self.ime_pending = true;
                4
            }

            // 16-bit immediate loads
            0x01 => {
                let v = self.fetch16();
                self.set_bc(v);
                12
            }
            0x11 => {
                let v = self.fetch16();
                self.set_de(v);
                12
            }
            0x21 => {
                let v = self.fetch16();
                self.set_hl(v);
                12
            }
            0x31 => {
                self.sp = self.fetch16();
                12
            }

            // Indirect 8-bit loads
            0x02 => {
                self.write8(self.bc(), self.a);
                8
            }
            0x12 => {
                self.write8(self.de(), self.a);
                8
            }
            0x22 => {
                let hl = self.hl();
                self.write8(hl, self.a);
                self.set_hl(hl.wrapping_add(1));
                8
            }
            0x32 => {
                let hl = self.hl();
                self.write8(hl, self.a);
                self.set_hl(hl.wrapping_sub(1));
                8
            }
            0x0A => {
                self.a = self.read8(self.bc());
                8
            }
            0x1A => {
                self.a = self.read8(self.de());
                8
            }
            0x2A => {
                let hl = self.hl();
                self.a = self.read8(hl);
                self.set_hl(hl.wrapping_add(1));
                8
            }
            0x3A => {
                let hl = self.hl();
                self.a = self.read8(hl);
                self.set_hl(hl.wrapping_sub(1));
                8
            }
            0x08 => {
                let addr = self.fetch16();
                let [lo, hi] = self.sp.to_le_bytes();
                self.write8(addr, lo);
                self.write8(addr.wrapping_add(1), hi);
                20
            }

            // 16-bit inc / dec / add HL
            0x03 => {
                self.set_bc(self.bc().wrapping_add(1));
                8
            }
            0x13 => {
                self.set_de(self.de().wrapping_add(1));
                8
            }
            0x23 => {
                self.set_hl(self.hl().wrapping_add(1));
                8
            }
            0x33 => {
                self.sp = self.sp.wrapping_add(1);
                8
            }
            0x0B => {
                self.set_bc(self.bc().wrapping_sub(1));
                8
            }
            0x1B => {
                self.set_de(self.de().wrapping_sub(1));
                8
            }
            0x2B => {
                self.set_hl(self.hl().wrapping_sub(1));
                8
            }
            0x3B => {
                self.sp = self.sp.wrapping_sub(1);
                8
            }
            0x09 | 0x19 | 0x29 | 0x39 => {
                let rhs = match (op >> 4) & 3 {
                    0 => self.bc(),
                    1 => self.de(),
                    2 => self.hl(),
                    _ => self.sp,
                };
                let hl = self.hl();
                let sum = u32::from(hl) + u32::from(rhs);
                let h = ((hl & 0x0FFF) + (rhs & 0x0FFF)) > 0x0FFF;
                self.set_hl(sum as u16);
                self.f = (self.f & FLAG_Z)
                    | (if h { FLAG_H } else { 0 })
                    | (if sum > 0xFFFF { FLAG_C } else { 0 });
                8
            }

            // 8-bit INC r / (HL)
            0x04 | 0x0C | 0x14 | 0x1C | 0x24 | 0x2C | 0x34 | 0x3C => {
                let r = (op >> 3) & 7;
                let old = self.get_reg_idx(r);
                let res = old.wrapping_add(1);
                self.set_reg_idx(r, res);
                self.f = (self.f & FLAG_C)
                    | (if res == 0 { FLAG_Z } else { 0 })
                    | (if (old & 0x0F) == 0x0F { FLAG_H } else { 0 });
                if r == 6 { 12 } else { 4 }
            }

            // 8-bit DEC r / (HL)
            0x05 | 0x0D | 0x15 | 0x1D | 0x25 | 0x2D | 0x35 | 0x3D => {
                let r = (op >> 3) & 7;
                let old = self.get_reg_idx(r);
                let res = old.wrapping_sub(1);
                self.set_reg_idx(r, res);
                self.f = (self.f & FLAG_C)
                    | FLAG_N
                    | (if res == 0 { FLAG_Z } else { 0 })
                    | (if (old & 0x0F) == 0 { FLAG_H } else { 0 });
                if r == 6 { 12 } else { 4 }
            }

            // 8-bit LD r, imm8
            0x06 | 0x0E | 0x16 | 0x1E | 0x26 | 0x2E | 0x36 | 0x3E => {
                let r = (op >> 3) & 7;
                let imm = self.fetch8();
                self.set_reg_idx(r, imm);
                if r == 6 { 12 } else { 8 }
            }

            // Accumulator rotates & flags
            0x07 => {
                let c = (self.a >> 7) & 1;
                self.a = self.a.rotate_left(1);
                self.f = if c != 0 { FLAG_C } else { 0 };
                4
            }
            0x0F => {
                let c = self.a & 1;
                self.a = self.a.rotate_right(1);
                self.f = if c != 0 { FLAG_C } else { 0 };
                4
            }
            0x17 => {
                let old_c = u8::from((self.f & FLAG_C) != 0);
                let new_c = (self.a >> 7) & 1;
                self.a = (self.a << 1) | old_c;
                self.f = if new_c != 0 { FLAG_C } else { 0 };
                4
            }
            0x1F => {
                let old_c = u8::from((self.f & FLAG_C) != 0);
                let new_c = self.a & 1;
                self.a = (self.a >> 1) | (old_c << 7);
                self.f = if new_c != 0 { FLAG_C } else { 0 };
                4
            }
            0x27 => {
                // DAA
                let mut adj = 0u8;
                let mut carry = (self.f & FLAG_C) != 0;
                if (self.f & FLAG_N) == 0 {
                    if carry || self.a > 0x99 {
                        adj |= 0x60;
                        carry = true;
                    }
                    if (self.f & FLAG_H) != 0 || (self.a & 0x0F) > 0x09 {
                        adj |= 0x06;
                    }
                    self.a = self.a.wrapping_add(adj);
                } else {
                    if carry {
                        adj |= 0x60;
                    }
                    if (self.f & FLAG_H) != 0 {
                        adj |= 0x06;
                    }
                    self.a = self.a.wrapping_sub(adj);
                }
                self.f = (if self.a == 0 { FLAG_Z } else { 0 })
                    | (self.f & FLAG_N)
                    | (if carry { FLAG_C } else { 0 });
                4
            }
            0x2F => {
                self.a = !self.a;
                self.f = (self.f & (FLAG_Z | FLAG_C)) | FLAG_N | FLAG_H;
                4
            }
            0x37 => {
                self.f = (self.f & FLAG_Z) | FLAG_C;
                4
            }
            0x3F => {
                self.f = (self.f & FLAG_Z) ^ ((self.f & FLAG_C) ^ FLAG_C);
                4
            }

            // Relative jumps JR
            0x18 => {
                let rel = self.fetch8() as i8;
                self.pc = self.pc.wrapping_add_signed(i16::from(rel));
                12
            }
            0x20 | 0x28 | 0x30 | 0x38 => {
                let rel = self.fetch8() as i8;
                let cc = (op >> 3) & 3;
                if self.cond_matches(cc) {
                    self.pc = self.pc.wrapping_add_signed(i16::from(rel));
                    12
                } else {
                    8
                }
            }

            // 8-bit register-to-register transfers (0x40..=0x7F except 0x76 HALT handled above)
            0x40..=0x7F => {
                if op == 0x40 && self.pc <= 0x4000 {
                    self.game_frames_completed += 1;
                }
                let dst = (op >> 3) & 7;
                let src = op & 7;
                let val = self.get_reg_idx(src);
                self.set_reg_idx(dst, val);
                if dst == 6 || src == 6 { 8 } else { 4 }
            }

            // 8-bit ALU register ops (0x80..=0xBF)
            0x80..=0xBF => {
                let src = op & 7;
                let val = self.get_reg_idx(src);
                match (op >> 3) & 7 {
                    0 => self.alu_add(val, false),
                    1 => self.alu_add(val, true),
                    2 => self.alu_sub(val, false),
                    3 => self.alu_sub(val, true),
                    4 => self.alu_and(val),
                    5 => self.alu_xor(val),
                    6 => self.alu_or(val),
                    _ => self.alu_cp(val),
                }
                if src == 6 { 8 } else { 4 }
            }

            // Immediate 8-bit ALU ops
            0xC6 => {
                let v = self.fetch8();
                self.alu_add(v, false);
                8
            }
            0xCE => {
                let v = self.fetch8();
                self.alu_add(v, true);
                8
            }
            0xD6 => {
                let v = self.fetch8();
                self.alu_sub(v, false);
                8
            }
            0xDE => {
                let v = self.fetch8();
                self.alu_sub(v, true);
                8
            }
            0xE6 => {
                let v = self.fetch8();
                self.alu_and(v);
                8
            }
            0xEE => {
                let v = self.fetch8();
                self.alu_xor(v);
                8
            }
            0xF6 => {
                let v = self.fetch8();
                self.alu_or(v);
                8
            }
            0xFE => {
                let v = self.fetch8();
                self.alu_cp(v);
                8
            }

            // Stack PUSH / POP
            0xC1 => {
                let v = self.pop16();
                self.set_bc(v);
                12
            }
            0xD1 => {
                let v = self.pop16();
                self.set_de(v);
                12
            }
            0xE1 => {
                let v = self.pop16();
                self.set_hl(v);
                12
            }
            0xF1 => {
                let v = self.pop16();
                self.set_af(v);
                12
            }
            0xC5 => {
                self.push16(self.bc());
                16
            }
            0xD5 => {
                self.push16(self.de());
                16
            }
            0xE5 => {
                self.push16(self.hl());
                16
            }
            0xF5 => {
                self.push16(self.af());
                16
            }

            // Control flow JP / CALL / RET / RETI / RST
            0xC3 => {
                self.pc = self.fetch16();
                16
            }
            0xE9 => {
                self.pc = self.hl();
                4
            }
            0xC2 | 0xCA | 0xD2 | 0xDA => {
                let addr = self.fetch16();
                if self.cond_matches((op >> 3) & 3) {
                    self.pc = addr;
                    16
                } else {
                    12
                }
            }
            0xCD => {
                let addr = self.fetch16();
                self.push16(self.pc);
                self.pc = addr;
                24
            }
            0xC4 | 0xCC | 0xD4 | 0xDC => {
                let addr = self.fetch16();
                if self.cond_matches((op >> 3) & 3) {
                    self.push16(self.pc);
                    self.pc = addr;
                    24
                } else {
                    12
                }
            }
            0xC9 => {
                self.pc = self.pop16();
                16
            }
            0xD9 => {
                self.pc = self.pop16();
                self.ime = true;
                16
            }
            0xC0 | 0xC8 | 0xD0 | 0xD8 => {
                if self.cond_matches((op >> 3) & 3) {
                    self.pc = self.pop16();
                    20
                } else {
                    8
                }
            }
            0xC7 | 0xCF | 0xD7 | 0xDF | 0xE7 | 0xEF | 0xF7 | 0xFF => {
                let vec_addr = u16::from(op & 0x38);
                self.push16(self.pc);
                self.pc = vec_addr;
                16
            }

            // High-page & absolute 8-bit I/O, SP arithmetic
            0xE0 => {
                let off = self.fetch8();
                self.write8(0xFF00 | u16::from(off), self.a);
                12
            }
            0xF0 => {
                let off = self.fetch8();
                self.a = self.read8(0xFF00 | u16::from(off));
                12
            }
            0xE2 => {
                self.write8(0xFF00 | u16::from(self.c), self.a);
                8
            }
            0xF2 => {
                self.a = self.read8(0xFF00 | u16::from(self.c));
                8
            }
            0xEA => {
                let addr = self.fetch16();
                self.write8(addr, self.a);
                16
            }
            0xFA => {
                let addr = self.fetch16();
                self.a = self.read8(addr);
                16
            }
            0xE8 => {
                let imm = self.fetch8() as i8;
                let u = imm as u8;
                let sp_lo = (self.sp & 0xFF) as u8;
                let h = ((sp_lo & 0x0F) + (u & 0x0F)) > 0x0F;
                let c = (u16::from(sp_lo) + u16::from(u)) > 0xFF;
                self.sp = self.sp.wrapping_add_signed(i16::from(imm));
                self.f = (if h { FLAG_H } else { 0 }) | (if c { FLAG_C } else { 0 });
                16
            }
            0xF8 => {
                let imm = self.fetch8() as i8;
                let u = imm as u8;
                let sp_lo = (self.sp & 0xFF) as u8;
                let h = ((sp_lo & 0x0F) + (u & 0x0F)) > 0x0F;
                let c = (u16::from(sp_lo) + u16::from(u)) > 0xFF;
                self.set_hl(self.sp.wrapping_add_signed(i16::from(imm)));
                self.f = (if h { FLAG_H } else { 0 }) | (if c { FLAG_C } else { 0 });
                12
            }
            0xF9 => {
                self.sp = self.hl();
                8
            }

            // CB-prefixed bit / rotate / shift ops
            0xCB => {
                let cb = self.fetch8();
                self.exec_cb(cb)
            }

            illegal => bail!(
                "illegal Sharp SM83 opcode 0x{illegal:02X} at PC=0x{:04X}",
                self.pc.wrapping_sub(1)
            ),
        };
        Ok(cycles)
    }

    fn exec_cb(&mut self, cb: u8) -> u32 {
        let r = cb & 7;
        let val = self.get_reg_idx(r);
        let group = cb >> 6;
        let sub = (cb >> 3) & 7;
        match group {
            0 => {
                let (res, carry) = match sub {
                    0 => (val.rotate_left(1), (val >> 7) != 0),
                    1 => (val.rotate_right(1), (val & 1) != 0),
                    2 => {
                        let old_c = u8::from((self.f & FLAG_C) != 0);
                        ((val << 1) | old_c, (val >> 7) != 0)
                    }
                    3 => {
                        let old_c = u8::from((self.f & FLAG_C) != 0);
                        ((val >> 1) | (old_c << 7), (val & 1) != 0)
                    }
                    4 => (val << 1, (val >> 7) != 0),
                    5 => (((val as i8) >> 1) as u8, (val & 1) != 0),
                    6 => (val.rotate_right(4), false),
                    _ => (val >> 1, (val & 1) != 0),
                };
                self.set_reg_idx(r, res);
                self.f = (if res == 0 { FLAG_Z } else { 0 }) | (if carry { FLAG_C } else { 0 });
                if r == 6 { 16 } else { 8 }
            }
            1 => {
                // BIT b, r
                let zero = (val & (1 << sub)) == 0;
                self.f = (self.f & FLAG_C) | FLAG_H | (if zero { FLAG_Z } else { 0 });
                if r == 6 { 12 } else { 8 }
            }
            2 => {
                // RES b, r
                self.set_reg_idx(r, val & !(1 << sub));
                if r == 6 { 16 } else { 8 }
            }
            _ => {
                // SET b, r
                self.set_reg_idx(r, val | (1 << sub));
                if r == 6 { 16 } else { 8 }
            }
        }
    }
}
