//! Sega Master System Memory Bus & Extended Sega Mapper (`0xFFFC..0xFFFF`) supporting up to 4 MiB ROM and 512 KiB Cart RAM.

use crate::rom::BANK_SIZE;

pub const CART_RAM_BANKS: usize = 32;
pub const SYSTEM_RAM_BYTES: usize = 8192;

/// Encodes a 5-bit Cartridge RAM bank index (`0..32`) into Sega Mapper register `0xFFFC` with Bit 3 (`0x08`) enabled.
/// Banks `0` (`0x08`) and `1` (`0x0C`) match standard 32 KiB Sega Master System SRAM cartridges bit-for-bit.
pub const fn encode_ram_ctrl(bank: u8) -> u8 {
    let b = bank & 0x1F;
    0x08 | ((b & 0x01) << 2) | ((b & 0x1E) << 3)
}

/// Decodes the 5-bit Cartridge RAM bank index (`0..32`) from Sega Mapper register `0xFFFC`.
pub const fn decode_ram_bank(ctrl: u8) -> usize {
    (((ctrl >> 2) & 0x01) | ((ctrl >> 3) & 0x1E)) as usize
}

/// True when `0xFFFC` Bit 3 (`0x08`) maps Cartridge RAM into Slot 2 (`0x8000..0xBFFF`).
pub const fn ram_enabled(ctrl: u8) -> bool {
    (ctrl & 0x08) != 0
}

/// Sega Mapper memory controller (`0x0000..0xFFFF`):
/// - `0x0000..0x03FF`: Fixed first 1 KiB of ROM Bank 0 (protects Z80 reset, `0x0038` IRQ, `0x0066` NMI vectors)
/// - `0x0400..0x3FFF`: Slot 0 ROM bank (`0xFFFD`, default `0`)
/// - `0x4000..0x7FFF`: Slot 1 ROM bank (`0xFFFE`, default `1`)
/// - `0x8000..0xBFFF`: Slot 2 ROM bank (`0xFFFF`, default `2`) OR Cartridge RAM bank `0..31` when `0xFFFC & 0x08 != 0`
/// - `0xC000..0xDFFF`: 8 KiB System RAM
/// - `0xE000..0xFFFF`: Mirror of 8 KiB System RAM, with writes to `0xFFFC..0xFFFF` updating mapper registers
#[derive(Clone, Debug)]
pub struct SegaMapper {
    rom: Vec<u8>,
    rom_banks: usize,
    cart_ram: Vec<[u8; BANK_SIZE]>,
    system_ram: [u8; SYSTEM_RAM_BYTES],
    reg_fffc: u8,
    slot_rom_banks: [u8; 3],
}

impl SegaMapper {
    pub fn new(rom: Vec<u8>) -> SegaMapper {
        let rom_banks = (rom.len() / BANK_SIZE).max(1);
        SegaMapper {
            rom,
            rom_banks,
            cart_ram: vec![[0u8; BANK_SIZE]; CART_RAM_BANKS],
            system_ram: [0u8; SYSTEM_RAM_BYTES],
            reg_fffc: 0,
            slot_rom_banks: [
                0,
                1 % (rom_banks as u8).max(1),
                2 % (rom_banks as u8).max(1),
            ],
        }
    }

    pub fn rom(&self) -> &[u8] {
        &self.rom
    }

    pub fn reg_fffc(&self) -> u8 {
        self.reg_fffc
    }

    pub fn slot_rom_bank(&self, slot: usize) -> u8 {
        self.slot_rom_banks[slot.min(2)]
    }

    pub fn read(&self, addr: u16) -> u8 {
        match addr {
            0x0000..=0x03FF => self.rom.get(usize::from(addr)).copied().unwrap_or(0xFF),
            0x0400..=0x3FFF => self.read_rom_slot(0, usize::from(addr)),
            0x4000..=0x7FFF => self.read_rom_slot(1, usize::from(addr - 0x4000)),
            0x8000..=0xBFFF => {
                let offset = usize::from(addr - 0x8000);
                if ram_enabled(self.reg_fffc) {
                    let bank = decode_ram_bank(self.reg_fffc);
                    self.cart_ram[bank][offset]
                } else {
                    self.read_rom_slot(2, offset)
                }
            }
            0xC000..=0xFFFF => self.system_ram[usize::from(addr) & 0x1FFF],
        }
    }

    pub fn write(&mut self, addr: u16, val: u8) {
        match addr {
            0x0000..=0x7FFF => {}
            0x8000..=0xBFFF => {
                if ram_enabled(self.reg_fffc) {
                    let bank = decode_ram_bank(self.reg_fffc);
                    self.cart_ram[bank][usize::from(addr - 0x8000)] = val;
                }
            }
            0xC000..=0xFFFF => {
                self.system_ram[usize::from(addr) & 0x1FFF] = val;
                match addr {
                    0xFFFC => self.reg_fffc = val,
                    0xFFFD => self.slot_rom_banks[0] = val,
                    0xFFFE => self.slot_rom_banks[1] = val,
                    0xFFFF => self.slot_rom_banks[2] = val,
                    _ => {}
                }
            }
        }
    }

    /// Direct inspection of linear Wasm memory across all 32 Cartridge RAM banks (`0..512 KiB`).
    pub fn read_cart_ram_linear(&self, linear_addr: usize) -> Option<u8> {
        let bank = linear_addr / BANK_SIZE;
        let off = linear_addr % BANK_SIZE;
        self.cart_ram.get(bank).map(|b| b[off])
    }

    fn read_rom_slot(&self, slot: usize, offset: usize) -> u8 {
        let bank = usize::from(self.slot_rom_banks[slot]) % self.rom_banks;
        self.rom
            .get(bank * BANK_SIZE + offset)
            .copied()
            .unwrap_or(0xFF)
    }
}
