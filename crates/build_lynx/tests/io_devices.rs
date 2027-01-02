//! Unit tests for `.lnx` cartridge reader, Mikey 4-channel audio registers, and 93C46 EEPROM.

use build_lynx::emu::io::{AudioRegs, Cartridge, Eeprom93C46};

#[test]
fn cartridge_parses_lnx_header_and_streams_blocks() {
    let mut lnx = vec![0u8; 64 + 512];
    lnx[0..4].copy_from_slice(b"LYNX");
    lnx[4..6].copy_from_slice(&256u16.to_le_bytes());
    lnx[8..10].copy_from_slice(&1u16.to_le_bytes());
    lnx[0x3C] = 0x01; // 93C46 EEPROM
    lnx[64] = 0x11;
    lnx[65] = 0x22;
    lnx[64 + 256] = 0xAB;

    let mut cart = Cartridge::from_lnx(&lnx).expect("valid .lnx");
    assert_eq!(cart.header.as_ref().unwrap().eeprom_type, 0x01);
    assert_eq!(cart.read_rcart0(), 0x11);
    assert_eq!(cart.read_rcart0(), 0x22);

    // Shift block number 1 into cartridge address register (bit 1 of IODAT clocked by SYSCTL1 bit 0).
    for bit in [0, 0, 0, 0, 0, 0, 0, 1] {
        let iodat = (bit as u8) << 1;
        cart.clock_address(0x00, iodat);
        cart.clock_address(0x01, iodat);
    }
    assert_eq!(cart.block, 1);
    assert_eq!(cart.read_rcart0(), 0xAB);
}

#[test]
fn audio_registers_and_93c46_eeprom_bitbang_work() {
    let mut audio = AudioRegs::default();
    assert!(audio.write_reg(0xFD20, 0x7F));
    assert!(audio.write_reg(0xFD50, 0x55));
    assert_eq!(audio.read_reg(0xFD20), Some(0x7F));
    assert_eq!(audio.read_reg(0xFD50), Some(0x55));

    let mut eeprom = Eeprom93C46::new_erased();
    let send = |ee: &mut Eeprom93C46, val: u32, bits: u8| {
        ee.clock(false, false, false);
        for i in (0..bits).rev() {
            let bit = ((val >> i) & 1) != 0;
            ee.clock(true, false, bit);
            ee.clock(true, true, bit);
        }
        ee.clock(false, false, false);
    };
    send(&mut eeprom, 0b1_0011_0000, 9); // EWEN
    send(&mut eeprom, (0b1_0100_0101_u32 << 16) | 0xBEEF, 25); // WRITE addr 5 = 0xBEEF
    assert_eq!(eeprom.read_word(5), 0xBEEF);

    // READ addr 5 via serial bit-bang.
    eeprom.clock(false, false, false);
    for i in (0..9).rev() {
        let bit = ((0b1_1000_0101_u32 >> i) & 1) != 0;
        eeprom.clock(true, false, bit);
        eeprom.clock(true, true, bit);
    }
    let mut out = 0u16;
    for _ in 0..16 {
        eeprom.clock(true, false, false);
        eeprom.clock(true, true, false);
        out = (out << 1) | u16::from(eeprom.data_out);
    }
    assert_eq!(out, 0xBEEF);
}
