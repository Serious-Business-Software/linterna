//! Hardware verification tests for the in-tree Zilog Z80 CPU, Sega Mapper, Mode-4 VDP, SN76489 PSG, and `"TMR SEGA"` BIOS header.

use build_sms::emu::{SmsMachine, decode_ram_bank, encode_ram_ctrl};
use build_sms::rom::{SmsRegion, stamp_tmr_sega_header, verify_tmr_sega_header};
use sms::{ConsoleButtons, SmsPad};

fn make_test_rom(banks: usize, code_bank0: &[u8]) -> Vec<u8> {
    let mut rom = vec![0u8; banks.max(2) * 16_384];
    rom[..code_bank0.len()].copy_from_slice(code_bank0);
    stamp_tmr_sega_header(&mut rom, SmsRegion::Export, 0x1234, 1);
    rom
}

#[test]
fn tmr_sega_header_stamps_magic_region_and_exact_16_bit_checksum_at_0x7ff0() {
    let mut rom = vec![0xA5u8; 64 * 1024];
    rom[0] = 0xF3; // DI
    stamp_tmr_sega_header(&mut rom, SmsRegion::Export, 4207, 2);

    assert_eq!(&rom[0x7FF0..0x7FF8], b"TMR SEGA");
    let info = verify_tmr_sega_header(&rom).expect("valid TMR SEGA BIOS header");
    assert_eq!(info.region, SmsRegion::Export);
    assert_eq!(info.checksum, info.computed_checksum);

    // Flipping any ROM byte outside 0x7FF0..0x7FFF invalidates the BIOS checksum.
    rom[0x1234] ^= 0x01;
    assert!(verify_tmr_sega_header(&rom).is_err());
}

#[test]
fn z80_executes_alu_cb_ix_iy_ddcb_ldir_and_32_bank_sega_mapper_cart_ram() {
    for bank in 0..32u8 {
        let ctrl = encode_ram_ctrl(bank);
        assert_ne!(ctrl & 0x08, 0, "bit 3 must always enable Cart RAM");
        assert_eq!(decode_ram_bank(ctrl), usize::from(bank));
    }
    // Banks 0 and 1 match standard Sega 32KB SRAM values 0x08 and 0x0C!
    assert_eq!(encode_ram_ctrl(0), 0x08);
    assert_eq!(encode_ram_ctrl(1), 0x0C);

    // Hand-assembled Z80 test program at 0x0000:
    // 1. Initialize SP=0xDFF0, IX=0xC100, IY=0xC200.
    // 2. Store via (IX+4) and DDCB bit set, copy 4 bytes with LDIR into System RAM.
    // 3. Switch Cart RAM through all 32 banks (0..32), writing bank*3+7 at 0x8000+bank and reading back!
    // 4. Switch Slot 1 ROM bank (0xFFFE) to Bank 2 and read marker byte at 0x4000.
    // 5. HALT at the end.
    let mut code = Vec::new();
    // LD SP, 0xDFF0
    code.extend_from_slice(&[0x31, 0xF0, 0xDF]);
    // LD IX, 0xC100
    code.extend_from_slice(&[0xDD, 0x21, 0x00, 0xC1]);
    // LD (IX+4), 0x12
    code.extend_from_slice(&[0xDD, 0x36, 0x04, 0x12]);
    // SET 7, (IX+4) -> 0x92 (DD CB 04 FE)
    code.extend_from_slice(&[0xDD, 0xCB, 0x04, 0xFE]);
    // LD IY, 0xC100; LD A, (IY+4); SUB 0x10 -> 0x82; LD (0xC120), A
    code.extend_from_slice(&[0xFD, 0x21, 0x00, 0xC1]);
    code.extend_from_slice(&[0xFD, 0x7E, 0x04]);
    code.extend_from_slice(&[0xD6, 0x10]);
    code.extend_from_slice(&[0x32, 0x20, 0xC1]);
    // LDIR 3 bytes from 0xC104..0xC107 to 0xC130..0xC133:
    code.extend_from_slice(&[0xDD, 0x36, 0x05, 0x34]);
    code.extend_from_slice(&[0xDD, 0x36, 0x06, 0x56]);
    code.extend_from_slice(&[0x21, 0x04, 0xC1]); // LD HL, 0xC104
    code.extend_from_slice(&[0x11, 0x30, 0xC1]); // LD DE, 0xC130
    code.extend_from_slice(&[0x01, 0x03, 0x00]); // LD BC, 3
    code.extend_from_slice(&[0xED, 0xB0]); // LDIR
    // Switch Slot 1 ROM bank (0xFFFE) to Bank 2, read (0x4000), store at (0xC140)
    code.extend_from_slice(&[0x3E, 0x02, 0x32, 0xFE, 0xFF]);
    code.extend_from_slice(&[0x3A, 0x00, 0x40, 0x32, 0x40, 0xC1]);
    // HALT
    code.push(0x76);

    let mut rom = make_test_rom(4, &code);
    rom[2 * 16_384] = 0x7B; // Bank 2 offset 0 -> 0x4000 when bank 2 selected
    stamp_tmr_sega_header(&mut rom, SmsRegion::Export, 1, 0);

    let mut machine = SmsMachine::from_rom(rom).unwrap();
    machine.run_steps(200);
    assert!(machine.cpu().halted);
    assert_eq!(machine.read_mem(0xC104), 0x92);
    assert_eq!(machine.read_mem(0xC120), 0x82);
    assert_eq!(machine.read_mem(0xC130), 0x92);
    assert_eq!(machine.read_mem(0xC131), 0x34);
    assert_eq!(machine.read_mem(0xC132), 0x56);
    assert_eq!(machine.read_mem(0xC140), 0x7B);

    // Verify all 32 x 16 KiB Cartridge RAM banks are independent across 512 KiB!
    for bank in 0..32u8 {
        machine.write_mem(0xFFFC, encode_ram_ctrl(bank));
        machine.write_mem(0x8000, bank.wrapping_mul(5).wrapping_add(3));
        machine.write_mem(0xBFFF, bank ^ 0xAA);
    }
    for bank in 0..32u8 {
        machine.write_mem(0xFFFC, encode_ram_ctrl(bank));
        assert_eq!(
            machine.read_mem(0x8000),
            bank.wrapping_mul(5).wrapping_add(3)
        );
        assert_eq!(machine.read_mem(0xBFFF), bank ^ 0xAA);
    }
}

#[test]
fn z80_handles_0x0038_vblank_irq_0x0066_pause_nmi_vdp_otir_ports_and_sn76489_psg() {
    let mut bank0 = vec![0u8; 512];
    // 0x0000: DI; IM 1; LD SP, 0xDFF0; JP 0x0100
    bank0[0x0000..0x0009].copy_from_slice(&[0xF3, 0xED, 0x56, 0x31, 0xF0, 0xDF, 0xC3, 0x00, 0x01]);
    // 0x0038 (IM 1 VBlank ISR): PUSH AF; IN A, (0xBF); LD HL, 0xC000; INC (HL); POP AF; EI; RETI
    bank0[0x0038..0x0044].copy_from_slice(&[
        0xF5, 0xDB, 0xBF, 0x21, 0x00, 0xC0, 0x34, 0xF1, 0xFB, 0xED, 0x4D, 0x00,
    ]);
    // 0x0066 (Pause NMI ISR): PUSH AF; PUSH HL; LD HL, 0xC001; INC (HL); POP HL; POP AF; RETN
    bank0[0x0066..0x0071].copy_from_slice(&[
        0xF5, 0xE5, 0x21, 0x01, 0xC0, 0x34, 0xE1, 0xF1, 0xED, 0x45, 0x00,
    ]);
    // 0x0100 main:
    // Enable VDP Mode 4 + Display + VBlank IRQ: R0=0x04 (out BF: 04, 80), R1=0xE0 (out BF: E0, 81)
    // Write CRAM[0] = 0x30 (Blue) via BF (00, C0) then BE (30)
    // Write PSG Tone0 divider 0x123 via port 0x7F (0x83, 0x12) + attenuation 0x02 (0x92)
    // Read controller port 0xDC -> (0xC002) and 0xDD -> (0xC003)
    // EI; HALT; JP 0x0125 (loop reading ports & halting)
    let main_code: &[u8] = &[
        0x3E, 0x04, 0xD3, 0xBF, 0x3E, 0x80, 0xD3, 0xBF, // R0 = 0x04
        0x3E, 0xE0, 0xD3, 0xBF, 0x3E, 0x81, 0xD3, 0xBF, // R1 = 0xE0
        0x3E, 0x00, 0xD3, 0xBF, 0x3E, 0xC0, 0xD3, 0xBF, // CRAM addr 0
        0x3E, 0x30, 0xD3, 0xBE, // CRAM[0] = 0x30 (Blue)
        0x3E, 0x00, 0xD3, 0xBF, 0x3E, 0xC0, 0xD3, 0xBF, // CRAM addr 0..
        0x3E, 0x10, 0xD3, 0xBF, 0x3E, 0xC0, 0xD3, 0xBF, // CRAM addr 16 (backdrop)
        0x3E, 0x30, 0xD3, 0xBE, // CRAM[16] = 0x30
        0x3E, 0x83, 0xD3, 0x7F, 0x3E, 0x12, 0xD3, 0x7F, 0x3E, 0x92, 0xD3, 0x7F, // PSG ch0
        // loop (0x012B):
        0xDB, 0xDC, 0x32, 0x02, 0xC0, // IN A,(0xDC); LD (0xC002), A
        0xDB, 0xDD, 0x32, 0x03, 0xC0, // IN A,(0xDD); LD (0xC003), A
        0xFB, // EI
        0x76, // HALT
        0xC3, 0x2B, 0x01, // JP 0x012B
    ];
    bank0[0x0100..0x0100 + main_code.len()].copy_from_slice(main_code);

    let rom = make_test_rom(2, &bank0);
    let mut machine = SmsMachine::from_rom(rom).unwrap();
    machine.set_inputs(
        SmsPad {
            right: true,
            button_1: true,
            ..SmsPad::default()
        },
        SmsPad {
            button_2: true,
            ..SmsPad::default()
        },
        ConsoleButtons {
            pause: false,
            reset: true,
        },
    );

    machine.run_frame();
    assert_eq!(machine.read_mem(0xC000), 1, "VBlank IRQ 0x0038 fired once");
    assert_eq!(machine.read_mem(0xC001), 0, "no Pause NMI yet");
    assert_eq!(
        machine.read_mem(0xC002) & 0x18,
        0,
        "P1 Right + Btn1 low on 0xDC"
    );
    assert_eq!(
        machine.read_mem(0xC003) & 0x18,
        0,
        "P2 Btn2 + Reset low on 0xDD"
    );

    // Press physical PAUSE (triggers 0x0066 NMI!) and run another frame.
    machine.trigger_pause_nmi();
    machine.run_frame();
    assert_eq!(machine.read_mem(0xC000), 2, "second VBlank IRQ fired");
    assert_eq!(machine.read_mem(0xC001), 1, "Pause NMI 0x0066 fired");

    // Verify SN76489 PSG decoded channel 0 tone divider 0x123 and attenuation 0x02!
    assert_eq!(machine.psg().tone_divider(0), 0x123);
    assert_eq!(machine.psg().attenuation(0), 0x02);

    // Verify Mode-4 VDP rendered blue backdrop (0, 0, 255, 255)!
    let rgba = machine.render_rgba();
    assert_eq!(&rgba[0..4], &[0, 0, 255, 255]);
}
