//! Nintendo Game Boy (`.gb`) cartridge header (`0x0100..0x014F`) stamping and boot-ROM checksum verification.

use anyhow::{Result, bail, ensure};

/// Exact 48-byte Nintendo scrolling boot graphic at `0x0104..0x0133` checked by the DMG boot ROM.
pub const NINTENDO_LOGO: [u8; 48] = [
    0xCE, 0xED, 0x66, 0x66, 0xCC, 0x0D, 0x00, 0x0B, 0x03, 0x73, 0x00, 0x83, 0x00, 0x0C, 0x00, 0x0D,
    0x00, 0x08, 0x11, 0x1F, 0x88, 0x89, 0x00, 0x0E, 0xDC, 0xCC, 0x6E, 0xE6, 0xDD, 0xDD, 0xD9, 0x99,
    0xBB, 0xBB, 0x67, 0x63, 0x6E, 0x0E, 0xEC, 0xCC, 0xDD, 0xDC, 0x99, 0x9F, 0xBB, 0xB9, 0x33, 0x3E,
];

/// Cartridge type `0x1B`: MBC5 + External RAM + Battery-backed saves.
pub const CART_TYPE_MBC5_RAM_BATTERY: u8 = 0x1B;
/// External RAM size code `0x04`: 128 KiB (`16 x 8 KiB` switchable banks).
pub const RAM_SIZE_128KB: u8 = 0x04;
/// One switchable bank of external RAM, as it shows at `0xA000..0xC000`.
pub const RAM_BANK_BYTES: usize = 8 * 1024;
/// The external RAM of every exported cartridge, which is the most that MBC5 has.
pub const RAM_BYTES: usize = ram_bytes(RAM_SIZE_128KB);

/// The external RAM that a header's size code (`0x0149`) stands for, 0 for an unknown one.
pub const fn ram_bytes(size_code: u8) -> usize {
    match size_code {
        0x02 => RAM_BANK_BYTES,
        0x03 => 4 * RAM_BANK_BYTES,
        0x04 => 16 * RAM_BANK_BYTES,
        0x05 => 8 * RAM_BANK_BYTES,
        _ => 0,
    }
}

/// Game Boy Color compatibility byte at `0x0143`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CgbMode {
    /// Runs on original DMG and Game Boy Color (`0x80`).
    #[default]
    Compatible,
    /// Original monochrome DMG header (`0x00`, uses all 16 title bytes `0x0134..=0x0143`).
    DmgOnly,
    /// Game Boy Color exclusive (`0xC0`).
    CgbOnly,
}

impl CgbMode {
    pub const fn flag_byte(self) -> u8 {
        match self {
            CgbMode::Compatible => 0x80,
            CgbMode::DmgOnly => 0x00,
            CgbMode::CgbOnly => 0xC0,
        }
    }
}

/// Cartridge header metadata stamped into `0x0100..0x014F`.
#[derive(Clone, Copy, Debug)]
pub struct HeaderSpec<'a> {
    pub title: &'a str,
    pub cgb: CgbMode,
    pub version: u8,
}

/// Computes the standard ROM size header code (`0x0148`) for a power-of-two ROM between 32 KiB and 8 MiB.
pub fn rom_size_code(rom_len: usize) -> Result<u8> {
    ensure!(
        rom_len >= 32 * 1024 && rom_len.is_power_of_two(),
        "Game Boy ROM size must be a power of two >= 32768 bytes, got {rom_len}"
    );
    let banks = rom_len / (16 * 1024);
    let code = match banks {
        2 => 0x00,
        4 => 0x01,
        8 => 0x02,
        16 => 0x03,
        32 => 0x04,
        64 => 0x05,
        128 => 0x06,
        256 => 0x07,
        512 => 0x08,
        _ => bail!("Game Boy MBC5 ROM supports up to 512 banks (8 MiB), got {banks} banks"),
    };
    Ok(code)
}

/// Computes the DMG boot ROM 8-bit header checksum over `0x0134..=0x014C`.
pub fn compute_header_checksum(rom: &[u8]) -> u8 {
    let mut sum = 0u8;
    for &byte in &rom[0x0134..=0x014C] {
        sum = sum.wrapping_sub(byte).wrapping_sub(1);
    }
    sum
}

/// Computes the 16-bit big-endian global cartridge checksum over all ROM bytes except `0x014E..=0x014F`.
pub fn compute_global_checksum(rom: &[u8]) -> u16 {
    let mut total = 0u16;
    for (idx, &byte) in rom.iter().enumerate() {
        if idx != 0x014E && idx != 0x014F {
            total = total.wrapping_add(u16::from(byte));
        }
    }
    total
}

/// Writes a complete, checksum-valid Game Boy header into `rom[0x0100..=0x014F]`.
pub fn stamp_cartridge_header(rom: &mut [u8], spec: &HeaderSpec<'_>) -> Result<()> {
    let size_code = rom_size_code(rom.len())?;

    // Entry point at 0x0100: NOP; JP 0x0150
    rom[0x0100..0x0104].copy_from_slice(&[0x00, 0xC3, 0x50, 0x01]);
    // Scrolling Nintendo boot logo
    rom[0x0104..0x0134].copy_from_slice(&NINTENDO_LOGO);

    // Title block (`0x0134..0x0142`, plus `0x0143` if DMG-only)
    rom[0x0134..=0x0143].fill(0);
    let max_title = if spec.cgb == CgbMode::DmgOnly { 16 } else { 15 };
    for (slot, ch) in rom[0x0134..0x0134 + max_title]
        .iter_mut()
        .zip(spec.title.chars())
    {
        let ascii = if ch.is_ascii() {
            ch.to_ascii_uppercase() as u8
        } else {
            b' '
        };
        *slot = if (0x20..=0x7E).contains(&ascii) {
            ascii
        } else {
            b' '
        };
    }
    if spec.cgb != CgbMode::DmgOnly {
        rom[0x0143] = spec.cgb.flag_byte();
    }

    // New licensee code "00"
    rom[0x0144] = b'0';
    rom[0x0145] = b'0';
    // SGB flag
    rom[0x0146] = 0x00;
    // Cartridge hardware mapper: MBC5 + RAM + Battery
    rom[0x0147] = CART_TYPE_MBC5_RAM_BATTERY;
    // ROM and External RAM sizes
    rom[0x0148] = size_code;
    rom[0x0149] = RAM_SIZE_128KB;
    // Destination: Non-Japanese / World
    rom[0x014A] = 0x01;
    // Old licensee: 0x33 indicates new licensee field is active
    rom[0x014B] = 0x33;
    // Mask ROM version
    rom[0x014C] = spec.version;

    // Header checksum (verified by real DMG/CGB boot ROM)
    rom[0x014D] = compute_header_checksum(rom);
    // Global checksum (big-endian u16)
    let global = compute_global_checksum(rom);
    rom[0x014E..=0x014F].copy_from_slice(&global.to_be_bytes());
    Ok(())
}

/// Validates a `.gb` ROM image's size, Nintendo logo, header checksum, and global checksum.
pub fn verify_header(rom: &[u8]) -> Result<()> {
    let expected_size_code = rom_size_code(rom.len())?;
    ensure!(
        rom[0x0104..0x0134] == NINTENDO_LOGO,
        "cartridge Nintendo boot logo at 0x0104..0x0133 is invalid"
    );
    ensure!(
        rom[0x0148] == expected_size_code,
        "header ROM size code 0x{:02X} does not match length {}",
        rom[0x0148],
        rom.len()
    );
    let expected_hdr = compute_header_checksum(rom);
    ensure!(
        rom[0x014D] == expected_hdr,
        "header checksum mismatch: stored 0x{:02X}, computed 0x{:02X}",
        rom[0x014D],
        expected_hdr
    );
    let stored_global = u16::from_be_bytes([rom[0x014E], rom[0x014F]]);
    let expected_global = compute_global_checksum(rom);
    ensure!(
        stored_global == expected_global,
        "global checksum mismatch: stored 0x{:04X}, computed 0x{:04X}",
        stored_global,
        expected_global
    );
    Ok(())
}
