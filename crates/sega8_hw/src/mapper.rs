//! Sega Mapper (`0xFFFC..0xFFFF`), 8 KiB mirrored Work RAM, 32 KiB 2-bank SRAM, and dirty-memory init.

pub const BANK_SIZE: usize = 0x4000;
pub const WORK_RAM_SIZE: usize = 0x2000;
pub const SRAM_SIZE: usize = 0x8000;

/// Initial RAM contents at power-on for testing clean boot without zero-initialized memory assumptions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RamInit {
    Zero,
    AllFf,
    Pattern55,
    Seeded(u64),
}

impl RamInit {
    pub fn fill(self, buf: &mut [u8], salt: u64) {
        match self {
            RamInit::Zero => buf.fill(0x00),
            RamInit::AllFf => buf.fill(0xFF),
            RamInit::Pattern55 => buf.fill(0x55),
            RamInit::Seeded(seed) => {
                let mut s = seed ^ salt ^ 0x9E37_79B9_7F4A_7C15;
                if s == 0 {
                    s = 0xA5A5_5A5A_1234_5678;
                }
                for b in buf.iter_mut() {
                    s ^= s << 13;
                    s ^= s >> 7;
                    s ^= s << 17;
                    *b = (s >> 24) as u8;
                }
            }
        }
    }
}

/// Standard Sega 8-bit cartridge mapper shared by Sega Master System and Sega Game Gear.
#[derive(Clone, Debug)]
pub struct SegaMapper {
    rom: Vec<u8>,
    rom_banks: usize,
    work_ram: [u8; WORK_RAM_SIZE],
    sram: [u8; SRAM_SIZE],
    ram_ctrl: u8,
    slot_banks: [u8; 3],
}

impl SegaMapper {
    pub fn new(mut rom: Vec<u8>, init: RamInit) -> Self {
        if rom.is_empty() {
            rom.resize(BANK_SIZE * 2, 0xFF);
        } else if !rom.len().is_multiple_of(BANK_SIZE) {
            let padded = rom.len().div_ceil(BANK_SIZE) * BANK_SIZE;
            rom.resize(padded, 0xFF);
        }
        let rom_banks = (rom.len() / BANK_SIZE).max(1);
        let mut work_ram = [0u8; WORK_RAM_SIZE];
        let mut sram = [0u8; SRAM_SIZE];
        init.fill(&mut work_ram, 0x01);
        init.fill(&mut sram, 0x02);
        Self {
            rom,
            rom_banks,
            work_ram,
            sram,
            ram_ctrl: 0,
            slot_banks: [0, 1, 2],
        }
    }

    /// Replaces battery-backed SRAM Bank 1 (`0x4000..0x8000`) while keeping Bank 0 and Work RAM dirty.
    pub fn load_save_bank(&mut self, bytes: &[u8]) {
        let n = bytes.len().min(BANK_SIZE);
        self.sram[BANK_SIZE..BANK_SIZE + n].copy_from_slice(&bytes[..n]);
    }

    /// Returns a slice of battery-backed SRAM Bank 1 (`0x4000..0x8000`).
    pub fn save_bank(&self) -> &[u8] {
        &self.sram[BANK_SIZE..]
    }

    pub fn work_ram(&self) -> &[u8] {
        &self.work_ram
    }

    pub fn sram(&self) -> &[u8] {
        &self.sram
    }

    pub fn ram_ctrl(&self) -> u8 {
        self.ram_ctrl
    }

    pub fn slot_banks(&self) -> [u8; 3] {
        self.slot_banks
    }

    fn sram_enabled(&self) -> bool {
        (self.ram_ctrl & 0x08) != 0
    }

    fn sram_bank_offset(&self) -> usize {
        if (self.ram_ctrl & 0x04) != 0 {
            BANK_SIZE
        } else {
            0
        }
    }

    fn read_rom(&self, bank: u8, offset: usize) -> u8 {
        let b = usize::from(bank) % self.rom_banks;
        self.rom[b * BANK_SIZE + offset]
    }

    pub fn read(&self, addr: u16) -> u8 {
        let a = usize::from(addr);
        match a {
            0x0000..=0x03FF => self.read_rom(0, a),
            0x0400..=0x3FFF => self.read_rom(self.slot_banks[0], a),
            0x4000..=0x7FFF => self.read_rom(self.slot_banks[1], a - 0x4000),
            0x8000..=0xBFFF => {
                if self.sram_enabled() {
                    self.sram[self.sram_bank_offset() + (a - 0x8000)]
                } else {
                    self.read_rom(self.slot_banks[2], a - 0x8000)
                }
            }
            _ => self.work_ram[a & 0x1FFF],
        }
    }

    pub fn write(&mut self, addr: u16, val: u8) {
        let a = usize::from(addr);
        match a {
            0x8000..=0xBFFF if self.sram_enabled() => {
                let idx = self.sram_bank_offset() + (a - 0x8000);
                self.sram[idx] = val;
            }
            0xC000..=0xFFFF => {
                self.work_ram[a & 0x1FFF] = val;
                match addr {
                    0xFFFC => self.ram_ctrl = val,
                    0xFFFD => self.slot_banks[0] = val,
                    0xFFFE => self.slot_banks[1] = val,
                    0xFFFF => self.slot_banks[2] = val,
                    _ => {}
                }
            }
            _ => {}
        }
    }
}
