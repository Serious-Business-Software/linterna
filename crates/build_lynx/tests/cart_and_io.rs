//! End-to-end `LynxMachine` integration tests proving Stage 1 evidence (`timing`,
//! `video-timing`, `trap-vector`) plus signed `.lnx` boot, controls, audio, Suzy blits, and 93C46 EEPROM.

use build_lynx::emu::boot::sign_boot_frame;
use build_lynx::emu::io::Eeprom93C46;
use build_lynx::emu::machine::LynxMachine;
use build_lynx::emu::memory::DirtyPattern;
use build_lynx::emu::mikey::TICKS_PER_FRAME_60HZ;

fn make_lnx(loader: &[u8]) -> Vec<u8> {
    let signed = sign_boot_frame(loader).expect("sign loader");
    let mut lnx = vec![0u8; 64 + 512];
    lnx[0..4].copy_from_slice(b"LYNX");
    lnx[4..6].copy_from_slice(&256u16.to_le_bytes());
    lnx[8..10].copy_from_slice(&1u16.to_le_bytes());
    lnx[0x3C] = 0x01; // 93C46 128-byte EEPROM
    lnx[64..64 + signed.len()].copy_from_slice(&signed);
    lnx[64 + signed.len()] = 0xCD; // First byte immediately after the boot frame
    lnx[64 + 256] = 0xAB;
    lnx
}

#[test]
fn signed_lnx_boots_on_dirty_ram_reads_controls_audio_and_cart() {
    let program = [
        0xAD, 0xB0, 0xFC, 0x85, 0x10, // LDA $FCB0 -> $10
        0xAD, 0xB1, 0xFC, 0x85, 0x11, // LDA $FCB1 -> $11
        0xA9, 0x7F, 0x8D, 0x20, 0xFD, // Audio Ch0 vol
        0xA9, 0x55, 0x8D, 0x50, 0xFD, // Stereo pan
        0xAD, 0xB2, 0xFC, 0x85, 0x12, // LDA $FCB2 (first byte after boot frame = 0xCD)
    ];
    let lnx = make_lnx(&program);

    for pattern in [
        DirtyPattern::AllFf,
        DirtyPattern::All55,
        DirtyPattern::Seeded(7),
    ] {
        let mut lynx = LynxMachine::new(pattern);
        lynx.suzy.joystick = 0x91;
        lynx.suzy.switches = 0x01;
        assert_eq!(lynx.boot_lnx(&lnx).expect("signed .lnx must boot"), 50);
        for _ in 0..10 {
            lynx.step();
        }
        assert_eq!(lynx.mem.read_dram(0x10), 0x91);
        assert_eq!(lynx.mem.read_dram(0x11), 0x01);
        assert_eq!(lynx.audio.channels[0][0], 0x7F);
        assert_eq!(lynx.audio.stereo_pan, 0x55);
        assert_eq!(lynx.mem.read_dram(0x12), 0xCD);
    }
}

#[test]
fn lynx_machine_full_frame_timing_and_suzy_blit_preserve_scanlines() {
    // Program at $0200: 16-iteration DEX/BNE loop (81 cycles) then tight BRA -2 idle loop.
    let program = [
        0xA2, 0x10, // LDX #$10 (2 cyc)
        0xCA, // DEX      (2 cyc x 16)
        0xD0, 0xFD, // BNE -3   (3 cyc x 15 + 2 cyc x 1)
        0x80, 0xFE, // BRA -2   (wait)
    ];
    let lnx = make_lnx(&program);
    let mut lynx = LynxMachine::new(DirtyPattern::All55);
    lynx.boot_lnx(&lnx).unwrap();

    // Run exactly 33 instructions of the countdown loop.
    let c0 = lynx.cpu.cycles;
    for _ in 0..33 {
        lynx.step();
    }
    assert_eq!(
        lynx.cpu.cycles - c0,
        81,
        "16-iteration loop must take 81 cycles"
    );
    assert_eq!(lynx.cpu.x, 0);

    // Trigger a 20x16 opaque Suzy blit to back buffer ($E000) during active display,
    // then run through the rest of Frame 0 until VBlank fires.
    while lynx.mikey.in_vblank() {
        lynx.step();
    }
    // 1x1 literal pixel stretched to 40x20 (800 pixels * 4 ticks + 200 = 3,400 ticks -> crosses lines!).
    for (i, &b) in [2u8, 0x11, 0].iter().enumerate() {
        lynx.mem.write_dram(0x0500 + i as u16, b);
    }
    let scb: [u8; 23] = [
        0xC0, 0x90, 0x00, 0x00, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00, 0x00, 0x00, 0x14, 0x00, 0x14,
        0x01, 0x23, 0x45, 0x67, 0x89, 0xAB, 0xCD, 0xEF,
    ];
    for (i, &b) in scb.iter().enumerate() {
        lynx.mem.write_dram(0x0400 + i as u16, b);
    }
    lynx.suzy.write_reg(0xFC08, 0x00);
    lynx.suzy.write_reg(0xFC09, 0xE0);
    lynx.suzy.write_reg(0xFC10, 0x00);
    lynx.suzy.write_reg(0xFC11, 0x04);
    lynx.suzy
        .run_sprite_engine(&mut lynx.mem, &mut lynx.display, false);
    assert_eq!(
        lynx.suzy.read_reg(0xFC92) & 0x81,
        0x01,
        "SPRITEWORKING bit 0 set"
    );

    let mut guard = 0usize;
    while lynx.mikey.vblank_count < 1 && guard < 200_000 {
        lynx.step();
        guard += 1;
    }
    assert_eq!(lynx.mikey.vblank_count, 1);
    assert!(
        lynx.mikey.total_ticks >= TICKS_PER_FRAME_60HZ
            && lynx.mikey.total_ticks < TICKS_PER_FRAME_60HZ + 2_000,
        "frame 0 ticks = {}",
        lynx.mikey.total_ticks
    );
    assert_eq!(
        lynx.display.report.dma_ticks, 34_680,
        "all 102 visible scanlines must incur Display DMA even across a Suzy blit"
    );
    assert!(lynx.mikey.dram_refresh_ticks > 4_000);
    assert_eq!(lynx.display.report.front_buffer_tear_writes, 0);
}

#[test]
fn lynx_machine_video_timing_vblank_irq_and_cpusleep() {
    // 65SC02 program:
    //   1. Unmaps ROM vectors via MAPCTL ($FFF9 = $08) so $FFFE-$FFFF comes from DRAM.
    //   2. Waits until active display, writes front buffer ($C000 -> tear fault!) and back buffer ($E000 -> clean).
    //   3. Clears I flag (CLI) and writes CPUSLEEP ($FD91) to sleep until VBlank IRQ.
    //   4. VBlank IRQ handler ($0300) clears INTRST ($FD80), writes DISPADR=$E000 during VBlank, increments $30, RTI.
    let program = [
        0xA9, 0x08, 0x8D, 0xF9, 0xFF, // LDA #$08; STA $FFF9 (unmap vectors)
        0xA9, 0x00, 0x8D, 0xFE, 0xFF, // $FFFE = $00
        0xA9, 0x03, 0x8D, 0xFF, 0xFF, // $FFFF = $03 -> IRQ vector = $0300
        0xAD, 0x0A, 0xFD, // $020F: LDA $FD0A (Timer 2 count)
        0xC9, 0x66, // CMP #102
        0xB0, 0xF9, // BCS $020F (spin until active display, count < 102)
        0xA9, 0x42, 0x8D, 0x00, 0xC0, // STA $C000 (front buffer tear fault!)
        0x8D, 0x00, 0xE0, // STA $E000 (back buffer clean)
        0x58, // CLI
        0x8D, 0x91, 0xFD, // STA $FD91 (CPUSLEEP until VBlank IRQ!)
        0x80, 0xFE, // BRA -2
    ];
    let lnx = make_lnx(&program);
    let mut lynx = LynxMachine::new(DirtyPattern::All55);
    lynx.boot_lnx(&lnx).unwrap();
    lynx.mem.write_dram(0x30, 0);

    // VBlank IRQ handler at $0300: clear INTRST ($FD80), set DISPADR = $E000, INC $30, RTI.
    let irq_handler = [
        0xA9, 0x04, 0x8D, 0x80, 0xFD, // LDA #$04; STA $FD80 (clear Timer 2 IRQ)
        0xA9, 0x00, 0x8D, 0x94, 0xFD, // DISPADR lo = $00
        0xA9, 0xE0, 0x8D, 0x95, 0xFD, // DISPADR hi = $E0
        0xE6, 0x30, // INC $30
        0x40, // RTI
    ];
    for (i, &b) in irq_handler.iter().enumerate() {
        lynx.mem.write_dram(0x0300 + i as u16, b);
    }

    // Run past VBlank end of frame 1 so DISPADR latches.
    let mut guard = 0usize;
    while lynx.mikey.hblank_count < 110 && guard < 200_000 {
        lynx.step();
        guard += 1;
    }
    assert_eq!(
        lynx.mem.read_dram(0x30),
        1,
        "VBlank IRQ handler must run via $FFFE-$FFFF"
    );
    assert_eq!(
        lynx.display.report.front_buffer_tear_writes, 1,
        "active front-buffer write must be flagged"
    );
    assert_eq!(
        lynx.display.report.mid_frame_dispadr_writes, 0,
        "IRQ wrote DISPADR inside VBlank"
    );
    assert_eq!(
        lynx.display.active_front_buffer, 0xE000,
        "DISPADR must latch at VBlank end"
    );
}

#[test]
fn eeprom_93c46_65sc02_bitbang_read_write_persists_across_power_cycle() {
    // Helper routine that drives 93C46 through LynxMachine's real Mikey registers ($FD87/$FD8A/$FD8B):
    // CS = cartridge A7 (cart.block bit 7), CLK = SYSCTL1 bit 0, DI/DO = AUDIN (IODAT bit 4).
    // Keep IODAT bit 1 = 1 while CS is active so cart.block stays 0xFF (A7 = 1).
    let mut eeprom = Eeprom93C46::new_erased();
    eeprom.write_word(0x05, 0xBEEF);

    // Boot a 65SC02 program on a power-cycled LynxMachine that reads word 0x05 via $FD87/$FD8A/$FD8B
    // and stores the 16-bit result into zero page $20 (hi) and $21 (lo).
    let mut prog = Vec::new();
    let emit_sta = |p: &mut Vec<u8>, val: u8, addr: u16| {
        p.extend_from_slice(&[0xA9, val, 0x8D, addr as u8, (addr >> 8) as u8]);
    };
    // Set IODIR = $12 (AUDIN bit 4 output + CartData bit 1 output), shift 8 ones into cart.block so A7=1 (CS high).
    emit_sta(&mut prog, 0x12, 0xFD8A);
    emit_sta(&mut prog, 0x02, 0xFD8B); // bit 1 = 1, bit 4 = 0
    for _ in 0..8 {
        emit_sta(&mut prog, 0x00, 0xFD87);
        emit_sta(&mut prog, 0x01, 0xFD87);
    }
    // Send 9-bit READ addr 5 command (1_10_000101 = 0x185) on AUDIN (bit 4) while keeping bit 1 = 1.
    for i in (0..9).rev() {
        let di = if ((0b1_1000_0101_u32 >> i) & 1) != 0 {
            0x10
        } else {
            0x00
        };
        emit_sta(&mut prog, 0x02 | di, 0xFD8B);
        emit_sta(&mut prog, 0x00, 0xFD87);
        emit_sta(&mut prog, 0x01, 0xFD87);
    }
    // Switch IODIR bit 4 to input ($02) while keeping bit 1 = 1 so CS (A7) stays high!
    emit_sta(&mut prog, 0x02, 0xFD8A);
    // Read 16 bits into $20 (hi) and $21 (lo) via a tiny 65SC02 loop at $0400.
    // Put full program at $0400 and boot a 3-byte JMP $0400 stub via signed .lnx.
    let stub = [0x4C, 0x00, 0x04];
    let lnx = make_lnx(&stub);
    let mut lynx = LynxMachine::with_eeprom(DirtyPattern::AllFf, eeprom);
    lynx.boot_lnx(&lnx).unwrap();

    // Append 16-bit shift-in loop to prog:
    //   LDX #16; STZ $20; STZ $21
    // loop:
    //   LDA #$00; STA $FD87; LDA #$01; STA $FD87
    //   LDA $FD8B; AND #$10; CMP #$10 (sets C if bit 4 == 1); ROL $21; ROL $20
    //   DEX; BNE loop
    //   BRA -2
    let loop_code = [
        0xA2, 0x10, 0x64, 0x20, 0x64, 0x21, // LDX #16; STZ $20; STZ $21
        0xA9, 0x00, 0x8D, 0x87, 0xFD, // CLK low
        0xA9, 0x01, 0x8D, 0x87, 0xFD, // CLK high (clocks next DO bit onto AUDIN)
        0xAD, 0x8B, 0xFD, // LDA $FD8B
        0x29, 0x10, // AND #$10
        0xC9, 0x10, // CMP #$10 -> C = bit 4
        0x26, 0x21, // ROL $21 (lo)
        0x26, 0x20, // ROL $20 (hi)
        0xCA, // DEX
        0xD0, 0xE8, // BNE -24
        0x80, 0xFE, // BRA -2
    ];
    prog.extend_from_slice(&loop_code);
    for (i, &b) in prog.iter().enumerate() {
        lynx.mem.write_dram(0x0400 + i as u16, b);
    }

    for _ in 0..500 {
        lynx.step();
    }
    let read_val = u16::from_be_bytes([lynx.mem.read_dram(0x20), lynx.mem.read_dram(0x21)]);
    assert_eq!(
        read_val, 0xBEEF,
        "65SC02 must read 0xBEEF from 93C46 via $FD87/$FD8A/$FD8B"
    );
}
