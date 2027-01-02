//! 64 KB shared page-mode DRAM and `MAPCTL` (`$FFF9`) address-space decoding.
//!
//! On the Atari Lynx, Suzy and Mikey Display DMA always see raw 64 KB physical DRAM,
//! bypassing `MAPCTL`. CPU reads and writes pass through `MAPCTL` (`$FFF9`), which maps
//! Suzy (`$FC00-$FCFF`), Mikey (`$FD00-$FDFF`), Boot ROM (`$FE00-$FFF7`), and vectors
//! (`$FFFA-$FFFF`) over the top of DRAM unless the corresponding disable bit is set.

/// Initial power-on fill pattern for all 64 KB of DRAM (`dirty-memory` evidence).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirtyPattern {
    /// Fill every byte of RAM with `0xFF`.
    AllFf,
    /// Fill every byte of RAM with `0x55`.
    All55,
    /// Fill every byte of RAM with a deterministic PRNG stream seeded by `seed`.
    Seeded(u64),
}

/// Decoded target of a CPU bus access under the current `MAPCTL` (`$FFF9`) state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BusRegion {
    /// Physical 64 KB DRAM.
    Dram,
    /// Suzy hardware registers (`$FC00-$FCFF`).
    Suzy,
    /// Mikey hardware registers (`$FD00-$FDFF`).
    Mikey,
    /// Mikey 512-byte boot ROM window (`$FE00-$FFF7`).
    Rom,
    /// Memory map control register (`$FFF9`), always visible to the CPU.
    MapCtl,
    /// 65SC02 hardware interrupt vectors (`$FFFA-$FFFF`).
    Vectors,
}

/// 64 KB physical DRAM plus `MAPCTL` (`$FFF9`) overlay state.
#[derive(Clone, Debug)]
pub struct Memory {
    dram: Box<[u8; 65536]>,
    mapctl: u8,
}

impl Memory {
    /// Creates 64 KB of DRAM initialized with `pattern` and `MAPCTL = 0x00` (all overlays mapped).
    pub fn new(pattern: DirtyPattern) -> Self {
        let mut dram = Box::new([0u8; 65536]);
        match pattern {
            DirtyPattern::AllFf => dram.fill(0xFF),
            DirtyPattern::All55 => dram.fill(0x55),
            DirtyPattern::Seeded(seed) => {
                // SplitMix64 stream so even seed 0 produces a non-zero pseudo-random RAM image.
                let mut state = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
                for chunk in dram.chunks_exact_mut(8) {
                    state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
                    let mut z = state;
                    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
                    z ^= z >> 31;
                    chunk.copy_from_slice(&z.to_le_bytes());
                }
            }
        }
        Self { dram, mapctl: 0x00 }
    }

    /// Returns the current `MAPCTL` (`$FFF9`) value.
    pub fn mapctl(&self) -> u8 {
        self.mapctl
    }

    /// Sets `MAPCTL` (`$FFF9`).
    pub fn set_mapctl(&mut self, value: u8) {
        self.mapctl = value;
    }

    /// Whether Suzy registers (`$FC00-$FCFF`) are visible to the CPU (`MAPCTL` bit 0 == 0).
    pub fn suzy_mapped(&self) -> bool {
        (self.mapctl & 0x01) == 0
    }

    /// Whether Mikey registers (`$FD00-$FDFF`) are visible to the CPU (`MAPCTL` bit 1 == 0).
    pub fn mikey_mapped(&self) -> bool {
        (self.mapctl & 0x02) == 0
    }

    /// Whether Boot ROM (`$FE00-$FFF7`) is visible to the CPU (`MAPCTL` bit 2 == 0).
    pub fn rom_mapped(&self) -> bool {
        (self.mapctl & 0x04) == 0
    }

    /// Whether ROM vectors (`$FFFA-$FFFF`) are visible to the CPU (`MAPCTL` bit 3 == 0).
    pub fn vectors_mapped(&self) -> bool {
        (self.mapctl & 0x08) == 0
    }

    /// Whether 4-tick sequential DRAM accesses are enabled (`MAPCTL` bit 7 == 0).
    pub fn sequential_enabled(&self) -> bool {
        (self.mapctl & 0x80) == 0
    }

    /// Classifies a CPU address according to `MAPCTL` (`$FFF9`).
    pub fn classify_cpu_addr(&self, addr: u16) -> BusRegion {
        match addr {
            0xFFF9 => BusRegion::MapCtl,
            0xFC00..=0xFCFF if self.suzy_mapped() => BusRegion::Suzy,
            0xFD00..=0xFDFF if self.mikey_mapped() => BusRegion::Mikey,
            0xFE00..=0xFFF7 if self.rom_mapped() => BusRegion::Rom,
            0xFFFA..=0xFFFF if self.vectors_mapped() => BusRegion::Vectors,
            _ => BusRegion::Dram,
        }
    }

    /// Direct physical DRAM read (used by Suzy blitter and Mikey Display DMA, bypassing `MAPCTL`).
    pub fn read_dram(&self, addr: u16) -> u8 {
        self.dram[usize::from(addr)]
    }

    /// Direct physical DRAM write (used by Suzy blitter, bypassing `MAPCTL`).
    pub fn write_dram(&mut self, addr: u16, value: u8) {
        self.dram[usize::from(addr)] = value;
    }

    /// Direct physical 16-bit little-endian DRAM read.
    pub fn read_dram_u16(&self, addr: u16) -> u16 {
        let lo = self.read_dram(addr);
        let hi = self.read_dram(addr.wrapping_add(1));
        u16::from_le_bytes([lo, hi])
    }

    /// Direct physical 16-bit little-endian DRAM write.
    pub fn write_dram_u16(&mut self, addr: u16, value: u16) {
        let [lo, hi] = value.to_le_bytes();
        self.write_dram(addr, lo);
        self.write_dram(addr.wrapping_add(1), hi);
    }

    /// Exposes the full 64 KB physical DRAM slice for inspection and Display DMA.
    pub fn dram(&self) -> &[u8; 65536] {
        &self.dram
    }

    /// CPU-routed read for DRAM and `MAPCTL`. Returns `None` for hardware-overlay regions.
    pub fn cpu_read_dram_or_mapctl(&self, addr: u16) -> Option<u8> {
        match self.classify_cpu_addr(addr) {
            BusRegion::Dram => Some(self.read_dram(addr)),
            BusRegion::MapCtl => Some(self.mapctl),
            _ => None,
        }
    }

    /// CPU-routed write for DRAM and `MAPCTL`. Returns `true` if handled, `false` for I/O or ROM.
    pub fn cpu_write_dram_or_mapctl(&mut self, addr: u16, value: u8) -> bool {
        match self.classify_cpu_addr(addr) {
            BusRegion::Dram => {
                self.write_dram(addr, value);
                true
            }
            BusRegion::MapCtl => {
                self.set_mapctl(value);
                true
            }
            _ => false,
        }
    }
}
