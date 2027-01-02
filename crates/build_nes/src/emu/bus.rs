//! Memory bus trait and dirty power-on RAM initialization.

/// Power-on fill pattern for uninitialized console RAM.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirtyPattern {
    AllFf,
    All55,
    Seeded(u64),
}

/// Fills `buf` with a deterministic non-zero power-on pattern.
pub fn fill_dirty(buf: &mut [u8], pattern: DirtyPattern) {
    match pattern {
        DirtyPattern::AllFf => buf.fill(0xFF),
        DirtyPattern::All55 => buf.fill(0x55),
        DirtyPattern::Seeded(seed) => {
            let mut state = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
            for chunk in buf.chunks_mut(8) {
                state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
                let mut z = state;
                z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
                z ^= z >> 31;
                let bytes = z.to_le_bytes();
                chunk.copy_from_slice(&bytes[..chunk.len()]);
            }
        }
    }
}

/// 16-bit CPU memory bus.
pub trait Bus {
    fn read(&mut self, addr: u16) -> u8;
    fn write(&mut self, addr: u16, val: u8);
}

/// Flat 64 KiB RAM bus for CPU unit tests and external instruction vectors.
#[derive(Clone, Debug)]
pub struct FlatBus {
    pub ram: [u8; 65536],
}

impl FlatBus {
    pub fn new(pattern: DirtyPattern) -> Self {
        let mut ram = [0u8; 65536];
        fill_dirty(&mut ram, pattern);
        Self { ram }
    }
}

impl Bus for FlatBus {
    fn read(&mut self, addr: u16) -> u8 {
        self.ram[usize::from(addr)]
    }

    fn write(&mut self, addr: u16, val: u8) {
        self.ram[usize::from(addr)] = val;
    }
}
