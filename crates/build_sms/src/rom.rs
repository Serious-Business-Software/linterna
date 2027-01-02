//! Sega Master System `"TMR SEGA"` BIOS header (`0x7FF0..0x7FFF`), region codes, and 16-bit ROM checksum.

use anyhow::{Result, bail, ensure};

pub const BANK_SIZE: usize = 16_384;
pub const HEADER_OFFSET: usize = 0x7FF0;
pub const TMR_SEGA_MAGIC: [u8; 8] = *b"TMR SEGA";

/// Sega Master System cartridge region nibble (`0x7FFF >> 4`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SmsRegion {
    /// SMS Japan (`3`).
    Japan,
    /// SMS Export / International (`4`).
    #[default]
    Export,
}

impl SmsRegion {
    pub const fn code(self) -> u8 {
        match self {
            SmsRegion::Japan => 3,
            SmsRegion::Export => 4,
        }
    }

    pub fn from_code(code: u8) -> Option<SmsRegion> {
        match code {
            3 => Some(SmsRegion::Japan),
            4 => Some(SmsRegion::Export),
            _ => None,
        }
    }

    pub fn parse(name: &str) -> Result<SmsRegion> {
        match name {
            "export" => Ok(SmsRegion::Export),
            "japan" => Ok(SmsRegion::Japan),
            other => bail!("sms_region must be \"export\" or \"japan\", not {other:?}"),
        }
    }
}

/// Parsed `"TMR SEGA"` BIOS header from `0x7FF0..0x7FFF`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TmrSegaHeader {
    pub checksum: u16,
    pub computed_checksum: u16,
    pub region: SmsRegion,
    pub size_code: u8,
    pub version: u8,
}

/// Standard Sega Master System BIOS ROM size code (`0x7FFF & 0x0F`) for a padded ROM length.
pub const fn rom_size_code(rom_len: usize) -> u8 {
    match rom_len {
        0..=0x8000 => 0x0C,           // 32 KiB
        0x8001..=0x1_0000 => 0x0E,    // 64 KiB
        0x1_0001..=0x2_0000 => 0x0F,  // 128 KiB
        0x2_0001..=0x4_0000 => 0x00,  // 256 KiB
        0x4_0001..=0x8_0000 => 0x01,  // 512 KiB
        0x8_0001..=0x10_0000 => 0x02, // 1 MiB
        // Commercial >1 MiB SMS cartridges set size_code 0x0C so BIOS checksums 0x0000..0x7FEF cleanly.
        _ => 0x0C,
    }
}

/// Upper byte bound summed by the Sega Master System BIOS for `size_code`.
pub const fn checksum_end_for_code(size_code: u8) -> Option<usize> {
    match size_code & 0x0F {
        0x0A => Some(0x2000),
        0x0B => Some(0x4000),
        0x0C => Some(0x8000),
        0x0D => Some(0xC000),
        0x0E => Some(0x1_0000),
        0x0F => Some(0x2_0000),
        0x00 => Some(0x4_0000),
        0x01 => Some(0x8_0000),
        0x02 => Some(0x10_0000),
        _ => None,
    }
}

/// Computes the 16-bit little-endian Sega Master System BIOS checksum over `rom` for `size_code`,
/// skipping the 16-byte header window `0x7FF0..0x7FFF`.
pub fn compute_sega_checksum(rom: &[u8], size_code: u8) -> Result<u16> {
    let end = checksum_end_for_code(size_code)
        .ok_or_else(|| anyhow::anyhow!("unsupported SMS ROM size code {size_code:#x}"))?;
    ensure!(
        rom.len() >= end.min(0x8000) && (end <= rom.len() || size_code == 0x0C),
        "ROM length {} is smaller than checksum range {end:#x}",
        rom.len()
    );
    let mut sum = 0u16;
    let first_end = HEADER_OFFSET.min(end).min(rom.len());
    for &b in &rom[..first_end] {
        sum = sum.wrapping_add(u16::from(b));
    }
    if end > 0x8000 && rom.len() > 0x8000 {
        for &b in &rom[0x8000..end.min(rom.len())] {
            sum = sum.wrapping_add(u16::from(b));
        }
    }
    Ok(sum)
}

/// Rounds `min_banks` (`>= 2`) up to a standard cartridge size (power-of-two up to 1 MiB, or 16 KiB multiple above).
pub fn padded_rom_len(min_banks: usize) -> usize {
    let raw = min_banks.max(2) * BANK_SIZE;
    for std_len in [
        32 * 1024,
        64 * 1024,
        128 * 1024,
        256 * 1024,
        512 * 1024,
        1024 * 1024,
    ] {
        if raw <= std_len {
            return std_len;
        }
    }
    raw.next_multiple_of(BANK_SIZE)
}

fn to_bcd_byte(n: u8) -> u8 {
    let v = n % 100;
    ((v / 10) << 4) | (v % 10)
}

/// Stamps a valid 16-byte `"TMR SEGA"` BIOS header at `0x7FF0..0x7FFF` with computed 16-bit ROM checksum.
pub fn stamp_tmr_sega_header(rom: &mut [u8], region: SmsRegion, product_code: u16, version: u8) {
    assert!(
        rom.len() >= 0x8000,
        "SMS ROM must be at least 32 KiB to hold 0x7FF0..0x7FFF header"
    );
    let size_code = rom_size_code(rom.len());
    rom[HEADER_OFFSET..HEADER_OFFSET + 8].copy_from_slice(&TMR_SEGA_MAGIC);
    rom[0x7FF8] = 0x00;
    rom[0x7FF9] = 0x00;
    let lo_bcd = to_bcd_byte((product_code % 100) as u8);
    let mid_bcd = to_bcd_byte(((product_code / 100) % 100) as u8);
    let hi_digit = ((product_code / 10_000) % 16) as u8;
    rom[0x7FFC] = lo_bcd;
    rom[0x7FFD] = mid_bcd;
    rom[0x7FFE] = (hi_digit << 4) | (version & 0x0F);
    rom[0x7FFF] = (region.code() << 4) | (size_code & 0x0F);

    let checksum = compute_sega_checksum(rom, size_code).expect("valid ROM size for checksum");
    let ck_le = checksum.to_le_bytes();
    rom[0x7FFA] = ck_le[0];
    rom[0x7FFB] = ck_le[1];
}

/// Validates a `.sms` cartridge image against the Sega Master System BIOS `"TMR SEGA"` header & checksum check.
pub fn verify_tmr_sega_header(rom: &[u8]) -> Result<TmrSegaHeader> {
    ensure!(
        rom.len() >= 0x8000 && rom.len().is_multiple_of(BANK_SIZE),
        "SMS ROM size {} must be a multiple of 16 KiB and at least 32 KiB",
        rom.len()
    );
    ensure!(
        rom[HEADER_OFFSET..HEADER_OFFSET + 8] == TMR_SEGA_MAGIC,
        "missing \"TMR SEGA\" signature at 0x7FF0..0x7FF7"
    );
    let region_size = rom[0x7FFF];
    let region = SmsRegion::from_code(region_size >> 4).ok_or_else(|| {
        anyhow::anyhow!("invalid SMS region code {:#x} in 0x7FFF", region_size >> 4)
    })?;
    let size_code = region_size & 0x0F;
    let checksum = u16::from_le_bytes([rom[0x7FFA], rom[0x7FFB]]);
    let computed_checksum = compute_sega_checksum(rom, size_code)?;
    ensure!(
        checksum == computed_checksum,
        "SMS BIOS checksum mismatch at 0x7FFA: header={checksum:#06x}, computed={computed_checksum:#06x}"
    );
    let version = rom[0x7FFE] & 0x0F;
    Ok(TmrSegaHeader {
        checksum,
        computed_checksum,
        region,
        size_code,
        version,
    })
}
