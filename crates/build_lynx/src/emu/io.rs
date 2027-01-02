//! Atari Lynx cartridge reader (`RCART0` `$FCB2`), Mikey 4-channel LFSR audio registers
//! (`$FD20-$FD50`), and 93C46 128-byte serial EEPROM (`IODIR`/`IODAT`/`SYSCTL1`).

/// 64-byte Handy `.lnx` cartridge header metadata.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LnxHeader {
    pub bank0_page_size: u16,
    pub bank1_page_size: u16,
    pub version: u16,
    pub rotation: u8,
    pub audin: u8,
    pub eeprom_type: u8,
}

/// Atari Lynx cartridge image and sequential block/offset reader (`RCART0` `$FCB2`).
#[derive(Clone, Debug, Default)]
pub struct Cartridge {
    pub header: Option<LnxHeader>,
    pub bank0: Vec<u8>,
    pub block: u8,
    pub offset: usize,
    page_size: usize,
    prev_clk: bool,
}

impl Cartridge {
    /// Parses a `.lnx` image (64-byte `"LYNX"` header + Bank 0 bytes).
    pub fn from_lnx(bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.len() < 64 || &bytes[0..4] != b"LYNX" {
            return Err("invalid .lnx header (expected 64 bytes starting with LYNX)");
        }
        let bank0_page_size = u16::from_le_bytes([bytes[4], bytes[5]]);
        if bank0_page_size < 256 {
            return Err("invalid .lnx bank0 page size (must be >= 256)");
        }
        let bank1_page_size = u16::from_le_bytes([bytes[6], bytes[7]]);
        let version = u16::from_le_bytes([bytes[8], bytes[9]]);
        let page_size = usize::from(bank0_page_size);
        Ok(Self {
            header: Some(LnxHeader {
                bank0_page_size,
                bank1_page_size,
                version,
                rotation: bytes[0x3A],
                audin: bytes[0x3B],
                eeprom_type: bytes[0x3C],
            }),
            bank0: bytes[64..].to_vec(),
            block: 0,
            offset: 0,
            page_size,
            prev_clk: false,
        })
    }

    /// Shifts a cartridge address bit into the block register on `SYSCTL1` (`$FD87`) clock rising edge
    /// and resets the 11-bit cartridge address ripple counter (`A0..A10`) while bit 0 is high.
    pub fn clock_address(&mut self, sysctl1: u8, iodat: u8) {
        let clk = (sysctl1 & 0x01) != 0;
        if clk {
            if !self.prev_clk {
                let bit = (iodat >> 1) & 0x01;
                self.block = (self.block << 1) | bit;
            }
            self.offset = 0;
        }
        self.prev_clk = clk;
    }

    /// Reads the next sequential byte from Bank 0 via `RCART0` (`$FCB2`) and clocks the address counter.
    pub fn read_rcart0(&mut self) -> u8 {
        let idx = usize::from(self.block) * self.page_size + (self.offset % self.page_size.max(1));
        if !self.prev_clk {
            self.offset = (self.offset + 1) % self.page_size.max(2048);
        }
        self.bank0.get(idx).copied().unwrap_or(0xFF)
    }

    /// Clocks the cartridge address ripple counter on a write to `RCART0` (`$FCB2`).
    pub fn write_rcart0(&mut self) {
        if !self.prev_clk {
            self.offset = (self.offset + 1) % self.page_size.max(2048);
        }
    }
}

/// Mikey 4-channel LFSR audio register bank (`$FD20-$FD3F`) + Lynx II stereo (`$FD40-$FD44`, `$FD50`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AudioRegs {
    pub channels: [[u8; 8]; 4],
    pub stereo_att: [u8; 5],
    pub stereo_pan: u8,
}

impl AudioRegs {
    pub fn read_reg(&self, addr: u16) -> Option<u8> {
        match addr {
            0xFD20..=0xFD3F => {
                let ch = usize::from((addr - 0xFD20) >> 3);
                Some(self.channels[ch][usize::from(addr & 7)])
            }
            0xFD40..=0xFD44 => Some(self.stereo_att[usize::from(addr - 0xFD40)]),
            0xFD50 => Some(self.stereo_pan),
            _ => None,
        }
    }

    pub fn write_reg(&mut self, addr: u16, value: u8) -> bool {
        match addr {
            0xFD20..=0xFD3F => {
                let ch = usize::from((addr - 0xFD20) >> 3);
                self.channels[ch][usize::from(addr & 7)] = value;
                true
            }
            0xFD40..=0xFD44 => {
                self.stereo_att[usize::from(addr - 0xFD40)] = value;
                true
            }
            0xFD50 => {
                self.stereo_pan = value;
                true
            }
            _ => false,
        }
    }
}

/// 93C46 128-byte (64 x 16-bit word) serial EEPROM for Atari Lynx homebrew saves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Eeprom93C46 {
    words: [u16; 64],
    write_enabled: bool,
    shift_in: u32,
    bits_in: u8,
    shift_out: u16,
    bits_out: u8,
    prev_clk: bool,
    pub data_out: bool,
}

impl Default for Eeprom93C46 {
    fn default() -> Self {
        Self::new_erased()
    }
}

impl Eeprom93C46 {
    /// Creates an erased 93C46 EEPROM (all 64 words = `0xFFFF`).
    pub fn new_erased() -> Self {
        Self {
            words: [0xFFFF; 64],
            write_enabled: false,
            shift_in: 0,
            bits_in: 0,
            shift_out: 0,
            bits_out: 0,
            prev_clk: false,
            data_out: true,
        }
    }

    /// Direct word read/write for host inspection and power-cycle persistence tests.
    pub fn read_word(&self, addr: u8) -> u16 {
        self.words[usize::from(addr & 0x3F)]
    }

    pub fn write_word(&mut self, addr: u8, value: u16) {
        self.words[usize::from(addr & 0x3F)] = value;
    }

    /// Updates serial pins (`cs`: cartridge A7 = `offset & 0x80`; `clk`: cartridge A1 = `offset & 0x02`;
    /// `di`: `AUDIN` = `IODAT` bit 4 when `IODIR` bit 4 output). Clocks 9-bit commands (`READ`/`EWEN`/`EWDS`) and 25-bit `WRITE`.
    pub fn clock(&mut self, cs: bool, clk: bool, di: bool) {
        if !cs {
            self.shift_in = 0;
            self.bits_in = 0;
            self.bits_out = 0;
            self.prev_clk = false;
            self.data_out = true;
            return;
        }
        if clk && !self.prev_clk {
            if self.bits_out > 0 {
                self.bits_out -= 1;
                self.data_out = ((self.shift_out >> self.bits_out) & 1) != 0;
            } else {
                if self.bits_in == 0 && !di {
                    self.prev_clk = clk;
                    return; // Wait for start bit (1)
                }
                self.shift_in = (self.shift_in << 1) | u32::from(di);
                self.bits_in += 1;
                if self.bits_in == 9 {
                    let op = (self.shift_in >> 6) & 0x03;
                    let addr = (self.shift_in & 0x3F) as u8;
                    if op == 0b10 {
                        self.shift_out = self.read_word(addr);
                        self.bits_out = 16;
                        self.data_out = false; // Dummy 0 bit before 16-bit word
                    } else if op == 0b00 {
                        let sub = (addr >> 4) & 0x03;
                        if sub == 0b11 {
                            self.write_enabled = true;
                        } else if sub == 0b00 {
                            self.write_enabled = false;
                        }
                        self.bits_in = 0;
                        self.shift_in = 0;
                    }
                } else if self.bits_in == 25 {
                    let op = (self.shift_in >> 22) & 0x03;
                    if op == 0b01 && self.write_enabled {
                        let addr = ((self.shift_in >> 16) & 0x3F) as u8;
                        self.write_word(addr, self.shift_in as u16);
                    }
                    self.bits_in = 0;
                    self.shift_in = 0;
                }
            }
        }
        self.prev_clk = clk;
    }
}
