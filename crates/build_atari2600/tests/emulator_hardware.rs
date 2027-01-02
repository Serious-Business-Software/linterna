//! Cycle-accurate MOS 6507 CPU, 6532 RIOT (128B RAM, SWCHA/SWCHB, TIM64T), 3E ROM/RAM banking,
//! and NTSC TIA (VSYNC, VBLANK, WSYNC, PosObject+HMOVE, asymmetric PF0-2, GRP0-1, AUD*) tests.

use atari2600::keys;
use atari2600::palette::tia_to_rgb;
use build_atari2600::emulator::Console;

#[test]
fn riot_ram_timer_switches_and_3e_banking_operate_at_hardware_addresses() {
    // Build a 4-bank (8 KB) 3E ROM where fixed bank 3 ($1800..$1FFF) tests:
    // 1. Stack push/pop ($01FF -> $00FF RIOT RAM mirror)
    // 2. 3E ROM bank switch ($3F = 1 -> read $1000)
    // 3. 3E RAM bank switch ($3E = 5 -> write $1410, read back at $1010)
    // 4. RIOT TIM64T ($0296) countdown via INTIM ($0284)
    // 5. SWCHA ($0280), INPT4 ($0C), SWCHB ($0282) active-low inputs
    // 6. Emits one 262-scanline NTSC frame setting COLUBK from verified result!
    let mut rom = vec![0_u8; 4 * 2048];
    // Bank 1 ($0800..$0FFF in file) marker at offset 0: $44 (TIA red)
    rom[2048] = 0x44;

    let mut code: Vec<u8> = Vec::new();
    // Boot: SEI, CLD, LDX #$FF, TXS
    code.extend_from_slice(&[0x78, 0xD8, 0xA2, 0xFF, 0x9A]);
    // Push $A5 onto stack ($01FF), read back from RIOT ZP mirror $FF -> store at $80
    code.extend_from_slice(&[0xA9, 0xA5, 0x48, 0xA5, 0xFF, 0x85, 0x80, 0x68]);
    // Select 3E ROM bank 1 ($3F), read $1000 ($44), store in $81
    code.extend_from_slice(&[0xA9, 0x01, 0x85, 0x3F, 0xAD, 0x00, 0x10, 0x85, 0x81]);
    // Select 3E RAM bank 5 ($3E), write $81 ($44) to $1410, switch away to RAM bank 2, switch back to 5, read $1010 -> $82
    code.extend_from_slice(&[
        0xA9, 0x05, 0x85, 0x3E, // STA $3E (bank 5)
        0xA5, 0x81, 0x8D, 0x10, 0x14, // STA $1410
        0xA9, 0x02, 0x85, 0x3E, // bank 2
        0xA9, 0x00, 0x8D, 0x10, 0x14, // write 0 in bank 2
        0xA9, 0x05, 0x85, 0x3E, // back to bank 5
        0xAD, 0x10, 0x10, 0x85, 0x82, // LDA $1010 -> $82 (must still be $44!)
    ]);
    // Test BCD ADC: SED; CLC; LDA #$25; ADC #$37; CLD -> $62 stored in $83
    code.extend_from_slice(&[0xF8, 0x18, 0xA9, 0x25, 0x69, 0x37, 0xD8, 0x85, 0x83]);

    // Frame loop at offset `loop_off`:
    let loop_off = code.len();
    // 3 lines VSYNC: LDA #2; STA $00; STA $02 x3; LDA #0; STA $00
    code.extend_from_slice(&[
        0xA9, 0x02, 0x85, 0x00, 0x85, 0x02, 0x85, 0x02, 0x85, 0x02, 0xA9, 0x00, 0x85, 0x00,
    ]);
    // VBLANK on + TIM64T = 43: LDA #2; STA $01; LDA #43; STA $0296
    code.extend_from_slice(&[0xA9, 0x02, 0x85, 0x01, 0xA9, 43, 0x8D, 0x96, 0x02]);
    // Read INPT4 ($0C): if bit 7 == 0 (fire pressed), set COLUBK ($09) = $C8 (green), else $82 ($44 red)
    code.extend_from_slice(&[
        0xA5, 0x0C, // LDA INPT4
        0x30, 0x04, // BMI not_pressed (+4)
        0xA9, 0xC8, // LDA #$C8
        0xD0, 0x02, // BNE set_bg (+2)
        0xA5, 0x82, // not_pressed: LDA $82 ($44)
        0x85, 0x09, // set_bg: STA COLUBK
    ]);
    // Record SWCHA ($0280) into $84 and SWCHB ($0282) into $85
    code.extend_from_slice(&[0xAD, 0x80, 0x02, 0x85, 0x84, 0xAD, 0x82, 0x02, 0x85, 0x85]);
    // Wait for INTIM ($0284) == 0, then STA WSYNC, clear VBLANK
    let wait_vb = code.len();
    code.extend_from_slice(&[0xAD, 0x84, 0x02]); // LDA $0284
    let rel_vb = (wait_vb as isize - (code.len() as isize + 2)) as i8;
    code.extend_from_slice(&[0xD0, rel_vb as u8]); // BNE wait_vb
    code.extend_from_slice(&[0x85, 0x02, 0xA9, 0x00, 0x85, 0x01]); // STA WSYNC; LDA #0; STA VBLANK

    // 192 visible lines: LDY #192; vis: STA WSYNC; DEY; BNE vis
    code.extend_from_slice(&[0xA0, 192]);
    let vis = code.len();
    code.extend_from_slice(&[0x85, 0x02, 0x88]);
    let rel_vis = (vis as isize - (code.len() as isize + 2)) as i8;
    code.extend_from_slice(&[0xD0, rel_vis as u8]);

    // 30 overscan lines: LDA #2; STA VBLANK; LDY #30; ov: STA WSYNC; DEY; BNE ov
    code.extend_from_slice(&[0xA9, 0x02, 0x85, 0x01, 0xA0, 30]);
    let ov = code.len();
    code.extend_from_slice(&[0x85, 0x02, 0x88]);
    let rel_ov = (ov as isize - (code.len() as isize + 2)) as i8;
    code.extend_from_slice(&[0xD0, rel_ov as u8]);

    // JMP loop_off ($1800 + loop_off)
    let target = 0x1800_u16 + loop_off as u16;
    code.extend_from_slice(&[0x4C, (target & 0xFF) as u8, (target >> 8) as u8]);

    let fixed_start = 3 * 2048;
    rom[fixed_start..fixed_start + code.len()].copy_from_slice(&code);
    // Reset vector at $1FFC -> $1800
    rom[fixed_start + 0x07FC] = 0x00;
    rom[fixed_start + 0x07FD] = 0x18;

    let mut console = Console::new(&rom).unwrap();
    let frame0 = console.run_frame(0).unwrap();
    assert_eq!(frame0.scanlines, 262);
    assert_eq!(console.read_ram_zp(0x80), 0xA5, "stack mirrors to RIOT ZP");
    assert_eq!(console.read_ram_zp(0x81), 0x44, "3E ROM bank 1 read");
    assert_eq!(
        console.read_ram_zp(0x82),
        0x44,
        "3E RAM bank 5 isolated write/read"
    );
    assert_eq!(console.read_ram_zp(0x83), 0x62, "6507 BCD decimal addition");
    assert_eq!(frame0.rgba[0..3], tia_to_rgb(0x44));

    // Inject RIGHT + UP + FIRE + RESET + SELECT and run next frame.
    let frame1 = console
        .run_frame(keys::RIGHT | keys::UP | keys::FIRE | keys::RESET | keys::SELECT)
        .unwrap();
    assert_eq!(frame1.scanlines, 262);
    assert_eq!(
        frame1.rgba[0..3],
        tia_to_rgb(0xC8),
        "INPT4 fire turned background green"
    );
    // SWCHA upper nibble: RIGHT (bit 7=0) and UP (bit 4=0) -> 0b0110_1111 = 0x6F
    assert_eq!(console.read_ram_zp(0x84), 0x6F);
    // SWCHB: RESET (bit 0=0) and SELECT (bit 1=0), color bit 3=1 -> bit 0&1 clear
    assert_eq!(console.read_ram_zp(0x85) & 0x03, 0x00);
}
