//! Hardware verification emulator for Mattel Intellivision:
//! General Instrument CP1610 16-bit CPU + System RAM + Cartridge ROM/RAM + STIC (enforcing VBlank-only register & GRAM
//! access and `$0020` display handshake) + GROM + AY-3-8914 PSG + Dual Hand Controllers.

use crate::cp1610::{Assembler, Cond, Reg, ShiftReg};
use crate::rom::RomImage;
use anyhow::Result;
use intellivision::grom::grom_card;
use intellivision::palette::PALETTE_RGBA;
use intellivision::render::render_rgba;
use intellivision::stic::{
    BACKTAB_CARDS, GRAM_CARDS, MOB_COUNT, Mob, PsgState, SCREEN_HEIGHT, SCREEN_WIDTH, SticFrame,
    SticMode,
};

/// Cycles during VBlank Period 1 when STIC `$0000..=$003F` and GRAM `$3800..=$39FF` are accessible to the CP1610.
pub const VBLANK_CYCLES: u64 = 3_800;
/// Active scan cycles between VBlank periods (generous budget; `run_cycles` fast-forwards once `_main_loop` reaches VBlank wait).
pub const ACTIVE_CYCLES: u64 = 120_000_000;

/// General Instrument CP1610 register and status flag state.
#[derive(Clone, Debug, Default)]
pub struct CpuState {
    pub r: [u16; 8],
    pub sign: bool,
    pub zero: bool,
    pub carry: bool,
    pub overflow: bool,
    pub interrupts_enabled: bool,
    /// Set for 1 instruction after `EIS` / `DIS` / `SDBD` so interrupts never split non-interruptible prefixes.
    pub non_interruptible: bool,
    pub sdbd: bool,
    pub halted: bool,
    pub cycles: u64,
}

/// Cartridge ROM page-select register (`0..=15`), switching `$A000..=$FFFF` across 16 x 24K-word code pages.
pub const CART_ROM_PAGE_REG: u16 = 0x9EFE;
pub const PAGED_ROM_START: u16 = 0xA000;
pub const PAGED_ROM_WORDS: usize = 0x6000;
pub const PAGED_ROM_PAGES: usize = 16;

/// Cartridge RAM bank-select register (`0..=63`), switching `$8800..=$97FF` across 64 x 4K-word (`512 KiB`) banks.
pub const CART_RAM_BANK_REG: u16 = 0x9EFF;
pub const BANKED_RAM_START: u16 = 0x8800;
pub const BANKED_RAM_END: u16 = 0x97FF;
pub const BANKED_RAM_WORDS: usize = 0x1000;
pub const BANKED_RAM_BANKS: usize = 64;

/// Complete in-tree Mattel Intellivision hardware emulator.
pub struct Emulator {
    cpu: CpuState,
    exec_rom: [u16; 0x0100],
    scratch_ram: [u8; 0x00F0],
    system_ram: [u16; 0x0160],
    stic_regs: [u16; 0x0040],
    stic_mode: SticMode,
    gram: [u8; GRAM_CARDS * 8],
    psg: PsgState,
    controllers: [u8; 2],
    cart_mem: Vec<u16>,
    cart_readable: Vec<bool>,
    cart_writable: Vec<bool>,
    ram_banks: Vec<[u16; BANKED_RAM_WORDS]>,
    active_ram_bank: usize,
    rom_pages: Vec<[u16; PAGED_ROM_WORDS]>,
    active_rom_page: usize,
    in_vblank: bool,
    handshake_this_vblank: bool,
    display_enabled: bool,
    irq_pending: bool,
}

impl Emulator {
    /// Decodes an Intellicart `.rom` image, maps its ROM segments and 16-bit Cartridge RAM windows, installs a
    /// clean-room boot/IRQ mini-EXEC at `$1000..$103F`, and resets the CP1610 to `$1000`.
    pub fn from_rom_bytes(rom_bytes: &[u8]) -> Result<Self> {
        let rom = RomImage::decode_icart(rom_bytes)?;
        Self::from_rom_image(&rom)
    }

    pub fn from_rom_image(rom: &RomImage) -> Result<Self> {
        let exec_words = build_mini_exec()?;
        let mut exec_rom = [0u16; 0x0100];
        exec_rom[..exec_words.len()].copy_from_slice(&exec_words);

        let mut cart_mem = vec![0u16; 0x1_0000];
        let mut cart_readable = vec![false; 0x1_0000];
        let mut cart_writable = vec![false; 0x1_0000];

        for addr in 0..=0xFFFFu16 {
            let idx = usize::from(addr);
            cart_readable[idx] = rom.is_readable(addr);
            cart_writable[idx] = rom.is_writable_16bit(addr);
        }
        let mut rom_pages = vec![[0u16; PAGED_ROM_WORDS]; PAGED_ROM_PAGES];
        for (seg_idx, seg) in rom.segments().iter().enumerate() {
            let page = usize::from(rom.block_page(seg_idx)) & (PAGED_ROM_PAGES - 1);
            for (i, &w) in seg.words.iter().enumerate() {
                let addr = usize::from(seg.start_addr) + i;
                if addr < cart_mem.len() {
                    cart_readable[addr] = true;
                    if addr >= usize::from(PAGED_ROM_START) {
                        rom_pages[page][addr - usize::from(PAGED_ROM_START)] = w;
                    }
                    if page == 0 {
                        cart_mem[addr] = w;
                    }
                }
            }
        }

        let mut cpu = CpuState::default();
        cpu.r[7] = 0x1000; // Hardware reset vector -> EXEC $1000

        Ok(Emulator {
            cpu,
            exec_rom,
            scratch_ram: [0; 0x00F0],
            system_ram: [0; 0x0160],
            stic_regs: [0; 0x0040],
            stic_mode: SticMode::ColorStack,
            gram: [0; GRAM_CARDS * 8],
            psg: PsgState::default(),
            controllers: [0xFF, 0xFF],
            cart_mem,
            cart_readable,
            cart_writable,
            ram_banks: vec![[0u16; BANKED_RAM_WORDS]; BANKED_RAM_BANKS],
            active_ram_bank: 0,
            rom_pages,
            active_rom_page: 0,
            in_vblank: false,
            handshake_this_vblank: false,
            display_enabled: false,
            irq_pending: false,
        })
    }

    pub const fn cpu(&self) -> &CpuState {
        &self.cpu
    }

    pub const fn psg(&self) -> &PsgState {
        &self.psg
    }

    pub const fn display_enabled(&self) -> bool {
        self.display_enabled
    }

    pub const fn stic_reg(&self, addr: u16) -> u16 {
        if addr < 0x0040 {
            self.stic_regs[addr as usize]
        } else {
            0
        }
    }

    pub const fn gram_byte(&self, offset: usize) -> u8 {
        if offset < self.gram.len() {
            self.gram[offset]
        } else {
            0
        }
    }

    /// Sets the raw active-low port byte on Hand Controller `player` (`0` = `$01FF` Left, `1` = `$01FE` Right).
    pub fn set_controller_port(&mut self, player: usize, raw_port_byte: u8) {
        if player < 2 {
            self.controllers[player] = raw_port_byte;
        }
    }

    /// Non-mutating memory inspection for tests (reads System RAM / Cartridge memory / STIC regardless of VBlank phase).
    pub fn read_word(&self, addr: u16) -> u16 {
        match addr {
            0x0000..=0x003F => self.stic_regs[usize::from(addr)],
            0x0100..=0x01EF => u16::from(self.scratch_ram[usize::from(addr - 0x0100)]),
            0x01F0..=0x01FD => u16::from(self.psg.regs[usize::from(addr - 0x01F0)]),
            0x01FE => u16::from(self.controllers[1]),
            0x01FF => u16::from(self.controllers[0]),
            0x0200..=0x035F => self.system_ram[usize::from(addr - 0x0200)],
            0x1000..=0x10FF => self.exec_rom[usize::from(addr - 0x1000)],
            0x3000..=0x37FF => {
                let off = usize::from(addr - 0x3000);
                u16::from(grom_card((off / 8) as u8)[off % 8])
            }
            0x3800..=0x39FF => u16::from(self.gram[usize::from(addr - 0x3800)]),
            _ => {
                let idx = usize::from(addr);
                if (BANKED_RAM_START..=BANKED_RAM_END).contains(&addr) && self.cart_writable[idx] {
                    return self.ram_banks[self.active_ram_bank]
                        [usize::from(addr - BANKED_RAM_START)];
                }
                if addr >= PAGED_ROM_START && self.cart_readable[idx] {
                    return self.rom_pages[self.active_rom_page]
                        [usize::from(addr - PAGED_ROM_START)];
                }
                if self.cart_readable[idx] {
                    self.cart_mem[idx]
                } else {
                    0xFFFF
                }
            }
        }
    }

    /// Runs one complete 60 Hz NTSC frame: opens VBlank (`$0000..=$003F` + GRAM accessible, asserts VBlank IRQ),
    /// runs [`VBLANK_CYCLES`], latches `$0020` display handshake, then runs [`ACTIVE_CYCLES`] with STIC & GRAM locked.
    pub fn step_frame(&mut self) {
        self.in_vblank = true;
        self.handshake_this_vblank = false;
        self.irq_pending = true;
        self.run_cycles(VBLANK_CYCLES);

        self.in_vblank = false;
        self.irq_pending = false;
        self.display_enabled = self.handshake_this_vblank;
        self.run_cycles(ACTIVE_CYCLES);
    }

    /// Executes the CP1610 for at least `budget` cycles (or until `HLT`), fast-forwarding pure VBlank wait spins.
    pub fn run_cycles(&mut self, budget: u64) {
        let target = self.cpu.cycles.saturating_add(budget);
        while !self.cpu.halted && self.cpu.cycles < target {
            if !self.in_vblank
                && self.cpu.interrupts_enabled
                && !self.cpu.non_interruptible
                && !self.cpu.sdbd
                && !self.irq_pending
                && self.is_at_vblank_wait_spin()
            {
                self.cpu.cycles = target;
                break;
            }
            self.step_instruction();
        }
    }

    fn is_at_vblank_wait_spin(&self) -> bool {
        let pc = self.cpu.r[7];
        // Pattern 1: unconditional self-branch `B .` (`0x0220, 0x0002`).
        if self.read_word(pc) == 0x0220 && self.read_word(pc.wrapping_add(1)) == 0x0002 {
            return true;
        }
        // Pattern 2: kernel `_main_loop` VBlank poll (`MVI $0358, R0; CMP $035A, R0; BEQ -6`) when $0358 == $035A.
        self.read_word(pc) == 0x0280
            && self.read_word(pc.wrapping_add(1)) == 0x0358
            && self.read_word(pc.wrapping_add(2)) == 0x0340
            && self.read_word(pc.wrapping_add(3)) == 0x035A
            && self.read_word(pc.wrapping_add(4)) == 0x0224
            && self.read_word(pc.wrapping_add(5)) == 0x0006
            && self.system_ram[0x0158] == self.system_ram[0x015A]
    }

    ///Snapshots the live hardware STIC + GRAM + BACKTAB + PSG registers into a [`SticFrame`].
    pub fn snapshot_stic_frame(&self) -> SticFrame {
        let mut frame = SticFrame::new(self.stic_mode);
        for i in 0..MOB_COUNT {
            frame.mobs[i] = Mob::from_registers(
                self.stic_regs[i],
                self.stic_regs[0x08 + i],
                self.stic_regs[0x10 + i],
            );
        }
        for i in 0..4 {
            frame.color_stack[i] = (self.stic_regs[0x28 + i] & 0x0F) as u8;
        }
        frame.border = (self.stic_regs[0x2C] & 0x0F) as u8;
        frame.delay_x = (self.stic_regs[0x30] & 0x07) as u8;
        frame.delay_y = (self.stic_regs[0x31] & 0x07) as u8;
        frame.border_ext = (self.stic_regs[0x32] & 0x03) as u8;
        frame
            .backtab
            .copy_from_slice(&self.system_ram[0..BACKTAB_CARDS]);
        for card in 0..GRAM_CARDS {
            for row in 0..8 {
                frame.gram[card][row] = self.gram[card * 8 + row];
            }
        }
        frame.gram_used = GRAM_CARDS as u8;
        frame.psg = self.psg;
        frame
    }

    /// Renders the current television picture (`160 x 96` RGBA8): blanks to border color if `$0020` was not written!
    pub fn render_rgba(&self) -> Vec<u8> {
        if !self.display_enabled {
            let border = (self.stic_regs[0x2C] & 0x0F) as usize;
            let rgba = PALETTE_RGBA[border];
            let mut blank = Vec::with_capacity(SCREEN_WIDTH * SCREEN_HEIGHT * 4);
            for _ in 0..(SCREEN_WIDTH * SCREEN_HEIGHT) {
                blank.extend_from_slice(&rgba);
            }
            return blank;
        }
        render_rgba(&self.snapshot_stic_frame())
    }

    fn bus_read(&mut self, addr: u16) -> u16 {
        match addr {
            0x0000..=0x003F => {
                if !self.in_vblank {
                    return 0x3FFF;
                }
                if addr == 0x0021 {
                    self.stic_mode = SticMode::ColorStack;
                }
                self.stic_regs[usize::from(addr)] & 0x3FFF
            }
            0x0100..=0x01EF => u16::from(self.scratch_ram[usize::from(addr - 0x0100)]),
            0x01F0..=0x01FD => u16::from(self.psg.regs[usize::from(addr - 0x01F0)]),
            0x01FE => u16::from(self.controllers[1]),
            0x01FF => u16::from(self.controllers[0]),
            0x0200..=0x035F => self.system_ram[usize::from(addr - 0x0200)],
            0x1000..=0x10FF => self.exec_rom[usize::from(addr - 0x1000)],
            0x3000..=0x37FF => {
                let off = usize::from(addr - 0x3000);
                u16::from(grom_card((off / 8) as u8)[off % 8])
            }
            0x3800..=0x39FF => {
                if self.in_vblank {
                    u16::from(self.gram[usize::from(addr - 0x3800)])
                } else {
                    0x00FF
                }
            }
            _ => {
                let idx = usize::from(addr);
                if (BANKED_RAM_START..=BANKED_RAM_END).contains(&addr) && self.cart_writable[idx] {
                    return self.ram_banks[self.active_ram_bank]
                        [usize::from(addr - BANKED_RAM_START)];
                }
                if addr >= PAGED_ROM_START && self.cart_readable[idx] {
                    return self.rom_pages[self.active_rom_page]
                        [usize::from(addr - PAGED_ROM_START)];
                }
                if self.cart_readable[idx] {
                    self.cart_mem[idx]
                } else {
                    0xFFFF
                }
            }
        }
    }

    fn bus_write(&mut self, addr: u16, val: u16) {
        match addr {
            0x0000..=0x003F => {
                // Authentic STIC hardware enforcement: CPU writes outside VBlank Period 1 are ignored!
                if !self.in_vblank {
                    return;
                }
                if addr == 0x0020 {
                    self.handshake_this_vblank = true;
                } else if addr == 0x0021 {
                    self.stic_mode = SticMode::FgBg;
                }
                self.stic_regs[usize::from(addr)] = val & 0x3FFF;
            }
            0x0100..=0x01EF => {
                self.scratch_ram[usize::from(addr - 0x0100)] = (val & 0x00FF) as u8;
            }
            0x01F0..=0x01FD => {
                self.psg.regs[usize::from(addr - 0x01F0)] = (val & 0x00FF) as u8;
            }
            0x01FE | 0x01FF => {}
            0x0200..=0x035F => {
                self.system_ram[usize::from(addr - 0x0200)] = val;
            }
            0x3800..=0x39FF => {
                // Authentic GRAM hardware enforcement: CPU writes outside VBlank are ignored!
                if self.in_vblank {
                    self.gram[usize::from(addr - 0x3800)] = (val & 0x00FF) as u8;
                }
            }
            _ => {
                let idx = usize::from(addr);
                if self.cart_writable[idx] {
                    if addr == CART_RAM_BANK_REG {
                        self.active_ram_bank = usize::from(val) & (BANKED_RAM_BANKS - 1);
                        self.cart_mem[idx] = val;
                    } else if addr == CART_ROM_PAGE_REG {
                        self.active_rom_page = usize::from(val) & (PAGED_ROM_PAGES - 1);
                        self.cart_mem[idx] = val;
                    } else if (BANKED_RAM_START..=BANKED_RAM_END).contains(&addr) {
                        self.ram_banks[self.active_ram_bank]
                            [usize::from(addr - BANKED_RAM_START)] = val;
                    } else {
                        self.cart_mem[idx] = val;
                    }
                }
            }
        }
    }

    fn fetch_pc(&mut self) -> u16 {
        let pc = self.cpu.r[7];
        self.cpu.r[7] = pc.wrapping_add(1);
        self.bus_read(pc)
    }

    fn set_sz(&mut self, val: u16) {
        self.cpu.sign = (val & 0x8000) != 0;
        self.cpu.zero = val == 0;
    }

    fn add_with_flags(&mut self, a: u16, b: u16, carry_in: u16) -> u16 {
        let sum32 = u32::from(a) + u32::from(b) + u32::from(carry_in);
        let res = (sum32 & 0xFFFF) as u16;
        self.cpu.carry = sum32 > 0xFFFF;
        self.cpu.overflow = ((!(a ^ b)) & (a ^ res) & 0x8000) != 0;
        self.set_sz(res);
        res
    }

    /// `a - b` on CP1610 (`a + ~b + 1`: `carry = true` when `a >= b` unsigned, i.e., no borrow).
    fn sub_with_flags(&mut self, a: u16, b: u16) -> u16 {
        self.add_with_flags(a, !b, 1)
    }

    fn eval_cond(&self, cond: u16) -> bool {
        let base = match cond & 0x07 {
            0x0 => true,
            0x1 => self.cpu.carry,
            0x2 => self.cpu.overflow,
            0x3 => !self.cpu.sign,
            0x4 => self.cpu.zero,
            0x5 => self.cpu.sign != self.cpu.overflow,
            0x6 => self.cpu.zero || (self.cpu.sign != self.cpu.overflow),
            _ => self.cpu.sign != self.cpu.carry,
        };
        if (cond & 0x08) != 0 { !base } else { base }
    }

    fn step_instruction(&mut self) {
        // Service pending VBlank interrupt if interrupts are enabled and previous op wasn't SDBD/EIS/DIS.
        if self.irq_pending && self.cpu.interrupts_enabled && !self.cpu.non_interruptible {
            self.irq_pending = false;
            self.cpu.interrupts_enabled = false;
            let sp = self.cpu.r[6];
            let pc = self.cpu.r[7];
            self.bus_write(sp, pc);
            self.cpu.r[6] = sp.wrapping_add(1);
            self.cpu.r[7] = 0x1004;
            self.cpu.cycles += 7;
        }

        let sdbd = core::mem::replace(&mut self.cpu.sdbd, false);
        self.cpu.non_interruptible = false;

        let op = self.fetch_pc() & 0x03FF;

        match op {
            0x0000 => {
                self.cpu.halted = true;
                self.cpu.cycles += 4;
            }
            0x0001 => {
                self.cpu.sdbd = true;
                self.cpu.non_interruptible = true;
                self.cpu.cycles += 4;
            }
            0x0002 => {
                self.cpu.interrupts_enabled = true;
                self.cpu.non_interruptible = true;
                self.cpu.cycles += 4;
            }
            0x0003 => {
                self.cpu.interrupts_enabled = false;
                self.cpu.non_interruptible = true;
                self.cpu.cycles += 4;
            }
            0x0004 => {
                let w1 = self.fetch_pc() & 0x03FF;
                let w2 = self.fetch_pc() & 0x03FF;
                let ret_sel = (w1 >> 8) & 0x03;
                let target = (((w1 >> 2) & 0x003F) << 10) | w2;
                match w1 & 0x03 {
                    0x01 => self.cpu.interrupts_enabled = true,
                    0x02 => self.cpu.interrupts_enabled = false,
                    _ => {}
                }
                let ret_addr = self.cpu.r[7];
                match ret_sel {
                    0 => self.cpu.r[4] = ret_addr,
                    1 => self.cpu.r[5] = ret_addr,
                    2 => self.cpu.r[6] = ret_addr,
                    _ => {}
                }
                self.cpu.r[7] = target;
                self.cpu.cycles += 12;
            }
            0x0008..=0x000F => {
                let d = usize::from(op & 7);
                let v = self.cpu.r[d].wrapping_add(1);
                self.cpu.r[d] = v;
                self.set_sz(v);
                self.cpu.cycles += 6;
            }
            0x0010..=0x0017 => {
                let d = usize::from(op & 7);
                let v = self.cpu.r[d].wrapping_sub(1);
                self.cpu.r[d] = v;
                self.set_sz(v);
                self.cpu.cycles += 6;
            }
            0x0018..=0x001F => {
                let d = usize::from(op & 7);
                let v = !self.cpu.r[d];
                self.cpu.r[d] = v;
                self.set_sz(v);
                self.cpu.cycles += 6;
            }
            0x0020..=0x0027 => {
                let d = usize::from(op & 7);
                let v = self.sub_with_flags(0, self.cpu.r[d]);
                self.cpu.r[d] = v;
                self.cpu.cycles += 6;
            }
            0x0028..=0x002F => {
                let d = usize::from(op & 7);
                let c = u16::from(self.cpu.carry);
                let v = self.add_with_flags(self.cpu.r[d], 0, c);
                self.cpu.r[d] = v;
                self.cpu.cycles += 6;
            }
            0x0030..=0x0033 => {
                let d = usize::from(op & 3);
                let nib = (if self.cpu.sign { 0x80 } else { 0 })
                    | (if self.cpu.zero { 0x40 } else { 0 })
                    | (if self.cpu.overflow { 0x20 } else { 0 })
                    | (if self.cpu.carry { 0x10 } else { 0 });
                self.cpu.r[d] = (nib << 8) | nib;
                self.cpu.cycles += 6;
            }
            0x0034..=0x0037 => {
                self.cpu.cycles += 6;
            }
            0x0038..=0x003F => {
                let s = usize::from(op & 7);
                let v = self.cpu.r[s];
                self.cpu.sign = (v & 0x0080) != 0;
                self.cpu.zero = (v & 0x0040) != 0;
                self.cpu.overflow = (v & 0x0020) != 0;
                self.cpu.carry = (v & 0x0010) != 0;
                self.cpu.cycles += 6;
            }
            0x0040..=0x007F => {
                let d = usize::from(op & 3);
                let by2 = (op & 0x0004) != 0;
                let mut v = self.cpu.r[d];
                match (op >> 3) & 0x07 {
                    0 => {
                        // SWAP
                        v = if by2 {
                            let lo = v & 0x00FF;
                            (lo << 8) | lo
                        } else {
                            v.rotate_left(8)
                        };
                    }
                    1 => {
                        // SLL
                        v <<= if by2 { 2 } else { 1 };
                    }
                    2 => {
                        // RLC
                        let steps = if by2 { 2 } else { 1 };
                        for _ in 0..steps {
                            let c_in = u16::from(self.cpu.carry);
                            self.cpu.carry = (v & 0x8000) != 0;
                            v = (v << 1) | c_in;
                        }
                    }
                    3 => {
                        // SLLC
                        let steps = if by2 { 2 } else { 1 };
                        for _ in 0..steps {
                            self.cpu.carry = (v & 0x8000) != 0;
                            v <<= 1;
                        }
                    }
                    4 => {
                        // SLR
                        v >>= if by2 { 2 } else { 1 };
                    }
                    5 => {
                        // SAR
                        v = ((v as i16) >> if by2 { 2 } else { 1 }) as u16;
                    }
                    6 => {
                        // RRC
                        let steps = if by2 { 2 } else { 1 };
                        for _ in 0..steps {
                            let c_in = if self.cpu.carry { 0x8000 } else { 0 };
                            self.cpu.carry = (v & 1) != 0;
                            v = (v >> 1) | c_in;
                        }
                    }
                    _ => {
                        // SARC
                        let steps = if by2 { 2 } else { 1 };
                        for _ in 0..steps {
                            self.cpu.carry = (v & 1) != 0;
                            v = ((v as i16) >> 1) as u16;
                        }
                    }
                }
                self.cpu.r[d] = v;
                self.set_sz(v);
                self.cpu.non_interruptible = true;
                self.cpu.cycles += if by2 { 8 } else { 6 };
            }
            0x0080..=0x01FF => {
                let s = usize::from((op >> 3) & 7);
                let d = usize::from(op & 7);
                let sv = self.cpu.r[s];
                let dv = self.cpu.r[d];
                match (op >> 6) & 7 {
                    2 => {
                        // MOVR
                        self.cpu.r[d] = sv;
                        self.set_sz(sv);
                    }
                    3 => {
                        // ADDR
                        let res = self.add_with_flags(dv, sv, 0);
                        self.cpu.r[d] = res;
                    }
                    4 => {
                        // SUBR: Rd = Rd - Rs
                        let res = self.sub_with_flags(dv, sv);
                        self.cpu.r[d] = res;
                    }
                    5 => {
                        // CMPR: Rd - Rs
                        let _ = self.sub_with_flags(dv, sv);
                    }
                    6 => {
                        // ANDR
                        let res = dv & sv;
                        self.cpu.r[d] = res;
                        self.set_sz(res);
                    }
                    _ => {
                        // XORR
                        let res = dv ^ sv;
                        self.cpu.r[d] = res;
                        self.set_sz(res);
                    }
                }
                self.cpu.cycles += if d == 7 { 7 } else { 6 };
            }
            0x0200..=0x023F => {
                let disp = self.fetch_pc();
                let backward = (op & 0x0020) != 0;
                let cond = op & 0x000F;
                if self.eval_cond(cond) {
                    if backward {
                        self.cpu.r[7] = self.cpu.r[7].wrapping_sub(disp);
                    } else {
                        self.cpu.r[7] = self.cpu.r[7].wrapping_add(disp);
                    }
                    self.cpu.cycles += 9;
                } else {
                    self.cpu.cycles += 7;
                }
            }
            0x0240..=0x027F => {
                // MVO (Move Out - store, never alters flags; non-interruptible on CP1610)
                let mode = usize::from((op >> 3) & 7);
                let s = usize::from(op & 7);
                let val = self.cpu.r[s];
                match mode {
                    0 => {
                        let addr = self.fetch_pc();
                        self.bus_write(addr, val);
                        self.cpu.cycles += 11;
                    }
                    1..=3 => {
                        let addr = self.cpu.r[mode];
                        self.bus_write(addr, val);
                        self.cpu.cycles += 9;
                    }
                    4..=6 => {
                        // R4, R5, and R6 (PSHR!) all post-increment on MVO@
                        let addr = self.cpu.r[mode];
                        self.cpu.r[mode] = addr.wrapping_add(1);
                        self.bus_write(addr, val);
                        self.cpu.cycles += 9;
                    }
                    _ => {
                        let addr = self.cpu.r[7];
                        self.cpu.r[7] = addr.wrapping_add(1);
                        self.bus_write(addr, val);
                        self.cpu.cycles += 9;
                    }
                }
                self.cpu.non_interruptible = true;
            }
            0x0280..=0x03FF => {
                // MVI, ADD, SUB, CMP, AND, XOR across Direct / Indirect / Stack / Immediate modes
                let group = (op >> 6) & 7; // 2=MVI, 3=ADD, 4=SUB, 5=CMP, 6=AND, 7=XOR
                let mode = usize::from((op >> 3) & 7);
                let d = usize::from(op & 7);
                let operand = self.read_mode_operand(mode, sdbd);
                let dv = self.cpu.r[d];
                match group {
                    2 => {
                        // MVI / MVII / PULR: CP1610 does NOT alter S,Z,C,O flags on MVI!
                        self.cpu.r[d] = operand;
                    }
                    3 => {
                        let res = self.add_with_flags(dv, operand, 0);
                        self.cpu.r[d] = res;
                    }
                    4 => {
                        let res = self.sub_with_flags(dv, operand);
                        self.cpu.r[d] = res;
                    }
                    5 => {
                        let _ = self.sub_with_flags(dv, operand);
                    }
                    6 => {
                        let res = dv & operand;
                        self.cpu.r[d] = res;
                        self.set_sz(res);
                    }
                    _ => {
                        let res = dv ^ operand;
                        self.cpu.r[d] = res;
                        self.set_sz(res);
                    }
                }
            }
            _ => {
                self.cpu.cycles += 6;
            }
        }
    }

    fn read_mode_operand(&mut self, mode: usize, sdbd: bool) -> u16 {
        match mode {
            0 => {
                let addr = self.fetch_pc();
                self.cpu.cycles += 10;
                self.bus_read(addr)
            }
            1..=3 => {
                let addr = self.cpu.r[mode];
                if sdbd {
                    let lo = self.bus_read(addr) & 0x00FF;
                    let hi = self.bus_read(addr) & 0x00FF;
                    self.cpu.cycles += 10;
                    lo | (hi << 8)
                } else {
                    self.cpu.cycles += 8;
                    self.bus_read(addr)
                }
            }
            4 | 5 => {
                if sdbd {
                    let a0 = self.cpu.r[mode];
                    let a1 = a0.wrapping_add(1);
                    self.cpu.r[mode] = a0.wrapping_add(2);
                    let lo = self.bus_read(a0) & 0x00FF;
                    let hi = self.bus_read(a1) & 0x00FF;
                    self.cpu.cycles += 10;
                    lo | (hi << 8)
                } else {
                    let addr = self.cpu.r[mode];
                    self.cpu.r[mode] = addr.wrapping_add(1);
                    self.cpu.cycles += 8;
                    self.bus_read(addr)
                }
            }
            6 => {
                // PULR / stack read: R6 PRE-decrements on CP1610!
                let addr = self.cpu.r[6].wrapping_sub(1);
                self.cpu.r[6] = addr;
                self.cpu.cycles += 11;
                self.bus_read(addr)
            }
            _ => {
                // Immediate via R7 (PC)
                if sdbd {
                    let lo = self.fetch_pc() & 0x00FF;
                    let hi = self.fetch_pc() & 0x00FF;
                    self.cpu.cycles += 10;
                    lo | (hi << 8)
                } else {
                    self.cpu.cycles += 8;
                    self.fetch_pc()
                }
            }
        }
    }
}

/// Clean-room mini-EXEC ROM at `$1000` (Reset -> `$500D` / `$5002`) and `$1004` (IRQ -> `($0101 << 8) | $0100`).
fn build_mini_exec() -> Result<Vec<u16>> {
    let mut asm = Assembler::new(0x1000);
    // $1000: Reset entry -> jump to boot stub at $1020 (leaving exact 4 words $1000..$1003 before IRQ vector $1004!)
    asm.dis(); // $1000 (1 word)
    asm.j("exec_reset"); // $1001..$1003 (3 words -> next word is EXACTLY $1004!)

    // $1004: Hardware IRQ vector! Saves R5, R0, status (GSWD), R1, R2, R3, R4 and vectors via $0100..$0101.
    assert_eq!(asm.current_addr(), 0x1004);
    asm.pshr(Reg::R5);
    asm.pshr(Reg::R0);
    asm.gswd(ShiftReg::R0);
    asm.pshr(Reg::R0);
    asm.pshr(Reg::R1);
    asm.pshr(Reg::R2);
    asm.pshr(Reg::R3);
    asm.pshr(Reg::R4);
    asm.mvi_direct(0x0101, Reg::R0);
    asm.swap(ShiftReg::R0, false);
    asm.add_direct(0x0100, Reg::R0);
    asm.jr(Reg::R0);

    // Boot dispatcher: initialize R6 = $02F1, check $500D init pointer first, then $5002 main pointer.
    asm.label("exec_reset");
    asm.mvii(0x02F1, Reg::R6);
    asm.mvi_direct(0x500D, Reg::R0);
    asm.tstr(Reg::R0);
    asm.branch(Cond::Beq, "boot_5002");
    asm.jr(Reg::R0);
    asm.label("boot_5002");
    asm.mvi_direct(0x5002, Reg::R0);
    asm.jr(Reg::R0);

    asm.finish()
}
