//! Genuine Sony SPC700 machine-code audio driver and 4-instrument BRR sample bank uploaded at ARAM `$0200`.
//!
//! Uploaded by the 65C816 boot routine using Nintendo's SPC700 IPL Boot ROM (`$AA`/`$BB` handshake on `$2140..$2143`).
//!
//! ### ARAM Memory Layout
//! - `$0200..$02FF`: SPC700 machine-code sound driver polling `$F4..$F7` (`APUIO0..APUIO3`) and programming S-DSP `$F2/$F3`
//! - `$0300..$030F`: 4-entry S-DSP BRR Sample Directory (`DIR = $03`):
//!   - Source `0`: Square wave (`$0310`)
//!   - Source `1`: Triangle wave (`$0319`)
//!   - Source `2`: Sawtooth wave (`$0322`)
//!   - Source `3`: Noise / metallic percussion (`$032B`)
//! - `$0310..$0333`: Four 9-byte looping BRR sample blocks

/// Base address in SPC700 64 KB Audio RAM where the sound driver is uploaded and started.
pub const SPC_DRIVER_ARAM_ADDR: u16 = 0x0200;

/// Assembles the complete 308-byte SPC700 sound driver + BRR directory + BRR sample blocks.
pub fn build_spc_driver_blob() -> Vec<u8> {
    let mut code = Vec::with_capacity(0x134);

    // Helper: MOV (dp), #imm -> SPC700 opcode 0x8F, imm, dp
    let mov_dp_imm = |out: &mut Vec<u8>, dp: u8, imm: u8| {
        out.extend_from_slice(&[0x8F, imm, dp]);
    };
    // Helper: write constant to S-DSP register via $F2 (DSPADDR) / $F3 (DSPDATA)
    let write_dsp_imm = |out: &mut Vec<u8>, reg: u8, val: u8| {
        mov_dp_imm(out, 0xF2, reg);
        mov_dp_imm(out, 0xF3, val);
    };

    // 1. Initialize S-DSP global registers:
    write_dsp_imm(&mut code, 0x6C, 0x20); // FLG: unmute, disable echo write
    write_dsp_imm(&mut code, 0x0C, 0x7F); // MVOLL: master left volume
    write_dsp_imm(&mut code, 0x1C, 0x7F); // MVOLR: master right volume
    write_dsp_imm(&mut code, 0x2C, 0x00); // EVOLL: echo off
    write_dsp_imm(&mut code, 0x3C, 0x00); // EVOLR: echo off
    write_dsp_imm(&mut code, 0x5C, 0x00); // KOFF: clear key-off
    write_dsp_imm(&mut code, 0x3D, 0x00); // NON: noise off (BRR samples used)
    write_dsp_imm(&mut code, 0x2D, 0x00); // PMON: pitch mod off
    write_dsp_imm(&mut code, 0x4D, 0x00); // EON: echo enable off
    write_dsp_imm(&mut code, 0x5D, 0x03); // DIR: sample directory at ARAM $0300

    // 2. Initialize DP $10 (`last_seq` = 0) and write ready ack `$00` to `$F4` (CPUIO0).
    mov_dp_imm(&mut code, 0x10, 0x00);
    mov_dp_imm(&mut code, 0xF4, 0x00);

    // 3. Main command polling loop:
    let poll_top = code.len();
    let poll_top_aram = SPC_DRIVER_ARAM_ADDR + (poll_top as u16);

    // MOV A, $F4 (0xE4, 0xF4)
    code.extend_from_slice(&[0xE4, 0xF4]);
    // If $F4 == 0, jump via 16-bit JMP !zero_handler (`BNE +3; JMP !zero_handler`):
    code.extend_from_slice(&[0xD0, 0x03, 0x5F]);
    let jmp_zero_patch = code.len();
    code.extend_from_slice(&[0x00, 0x00]);

    // CMP A, $10 (0x64, 0x10); BEQ poll_top (short backward branch, -11 bytes)
    code.extend_from_slice(&[0x64, 0x10]);
    let rel_back = (poll_top as isize) - ((code.len() + 2) as isize);
    assert!((-128..=127).contains(&rel_back));
    code.extend_from_slice(&[0xF0, (rel_back as i8) as u8]);

    // Save new seq: MOV $10, A (0xC4, 0x10)
    code.extend_from_slice(&[0xC4, 0x10]);

    // Snapshot ports $F5 (cmd), $F6 (pitch), $F7 (vol) into DP $12, $13, $14:
    code.extend_from_slice(&[0xE4, 0xF5, 0xC4, 0x12]);
    code.extend_from_slice(&[0xE4, 0xF6, 0xC4, 0x13]);
    code.extend_from_slice(&[0xE4, 0xF7, 0xC4, 0x14]);

    // Compute voice register base `(cmd & 0x07) << 4` into DP $11:
    // MOV A, $12; AND A, #$07 (0x28, 0x07); XCN A (0x9F); MOV $11, A
    code.extend_from_slice(&[0xE4, 0x12, 0x28, 0x07, 0x9F, 0xC4, 0x11]);

    // Helper: write value in DP `val_dp` to S-DSP `($11 | reg_low)`:
    let write_voice_dp = |out: &mut Vec<u8>, reg_low: u8, val_dp: u8| {
        out.extend_from_slice(&[
            0xE4, 0x11, 0x08, reg_low, 0xC4, 0xF2, 0xE4, val_dp, 0xC4, 0xF3,
        ]);
    };

    // VxVOLL (+0) and VxVOLR (+1) = $14 (volume & 0x7F)
    write_voice_dp(&mut code, 0x00, 0x14);
    write_voice_dp(&mut code, 0x01, 0x14);

    // VxPITCHL (+2) = ($13 << 4) & 0xFF -> XCN A; AND A, #$F0
    code.extend_from_slice(&[0xE4, 0x13, 0x9F, 0x28, 0xF0, 0xC4, 0x15]);
    write_voice_dp(&mut code, 0x02, 0x15);

    // VxPITCHH (+3) = ($13 >> 4) & 0x0F -> XCN A; AND A, #$0F
    code.extend_from_slice(&[0xE4, 0x13, 0x9F, 0x28, 0x0F, 0xC4, 0x15]);
    write_voice_dp(&mut code, 0x03, 0x15);

    // VxSRCN (+4) = ($12 >> 4) & 0x03 -> XCN A; AND A, #$03
    code.extend_from_slice(&[0xE4, 0x12, 0x9F, 0x28, 0x03, 0xC4, 0x15]);
    write_voice_dp(&mut code, 0x04, 0x15);

    // VxADSR1 (+5) = $DF, VxADSR2 (+6) = $A8
    mov_dp_imm(&mut code, 0x15, 0xDF);
    write_voice_dp(&mut code, 0x05, 0x15);
    mov_dp_imm(&mut code, 0x15, 0xA8);
    write_voice_dp(&mut code, 0x06, 0x15);

    // Key-On (`KON` = $4C): compute `1 << (cmd & 7)` using shift loop in X:
    code.extend_from_slice(&[0xE4, 0x12, 0x28, 0x07, 0x5D, 0xE8, 0x01]);
    let shift_loop = code.len();
    // CMP X, #$00 (0xC8, 0x00); BEQ shift_done (0xF0, 0x04); ASL A (0x1C); DEC X (0x1D); BRA shift_loop
    code.extend_from_slice(&[0xC8, 0x00, 0xF0, 0x04, 0x1C, 0x1D]);
    let shift_back = (shift_loop as isize) - ((code.len() + 2) as isize);
    assert!((-128..=127).contains(&shift_back));
    code.extend_from_slice(&[0x2F, (shift_back as i8) as u8]);
    // Write A to KON ($4C): MOV ($F2), #$4C; MOV $F3, A
    mov_dp_imm(&mut code, 0xF2, 0x4C);
    code.extend_from_slice(&[0xC4, 0xF3]);

    // Echo `last_seq` ($10) back to `$F4` and JMP !poll_top:
    code.extend_from_slice(&[0xE4, 0x10, 0xC4, 0xF4, 0x5F]);
    code.extend_from_slice(&poll_top_aram.to_le_bytes());

    // Zero sequence handler: reset $10 = 0, echo $00 on $F4, and JMP !poll_top:
    let zero_aram = SPC_DRIVER_ARAM_ADDR + (code.len() as u16);
    let [zlo, zhi] = zero_aram.to_le_bytes();
    code[jmp_zero_patch] = zlo;
    code[jmp_zero_patch + 1] = zhi;
    mov_dp_imm(&mut code, 0x10, 0x00);
    mov_dp_imm(&mut code, 0xF4, 0x00);
    code.push(0x5F);
    code.extend_from_slice(&poll_top_aram.to_le_bytes());

    assert!(
        code.len() <= 0x100,
        "SPC700 driver code fits inside $0200..$02FF ({} bytes)",
        code.len()
    );
    code.resize(0x100, 0x00);

    // 4. S-DSP BRR Sample Directory at ARAM $0300..$030F (offset 0x100..0x110):
    for i in 0..4u16 {
        let addr = 0x0310 + i * 9;
        code.extend_from_slice(&addr.to_le_bytes());
        code.extend_from_slice(&addr.to_le_bytes());
    }

    // 5. Four 9-byte looping BRR waveforms at ARAM $0310..$0333 (header 0xB3: range=11, filter=0, loop=1, end=1):
    // Wave 0: Square (+7 x 8, -7 x 8)
    code.extend_from_slice(&[0xB3, 0x77, 0x77, 0x77, 0x77, 0x99, 0x99, 0x99, 0x99]);
    // Wave 1: Triangle (ramp up & down)
    code.extend_from_slice(&[0xB3, 0x02, 0x46, 0x76, 0x42, 0x0E, 0xCA, 0x9A, 0xCE]);
    // Wave 2: Sawtooth (-7..+7)
    code.extend_from_slice(&[0xB3, 0x9A, 0xBC, 0xDE, 0xF0, 0x12, 0x34, 0x56, 0x77]);
    // Wave 3: Metallic Noise / Percussion
    code.extend_from_slice(&[0xB3, 0x79, 0x5B, 0x2E, 0x68, 0x1F, 0x4A, 0x78, 0x3C]);

    code
}
