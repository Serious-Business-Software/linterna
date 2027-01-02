use sega8_hw::machine::Machine;
use sega8_hw::mapper::RamInit;
use sega8_hw::vdp::{CYCLES_PER_FRAME, SystemKind};

#[test]
fn sms_timing_known_loop_and_ntsc_frame_budget() {
    // 256-iteration DJNZ (7 + 255*13 + 8 = 3,330 T) + LDIR 4 bytes (30 + 79 = 109 T) + HALT (4 T) = 3,443 T
    let mut rom = vec![0x00u8; 32 * 1024];
    rom[..16].copy_from_slice(&[
        0x06, 0x00, // LD B, 0 (7)
        0x10, 0xFE, // DJNZ -2 (255*13 + 8)
        0x21, 0x00, 0xC0, // LD HL, 0xC000 (10)
        0x11, 0x10, 0xC0, // LD DE, 0xC010 (10)
        0x01, 0x04, 0x00, // LD BC, 4 (10)
        0xED, 0xB0, // LDIR (21*3 + 16 = 79)
        0x76, // HALT (4)
    ]);
    let mut m = Machine::new(SystemKind::MasterSystem, rom, RamInit::Zero);
    for _ in 0..320 {
        if m.cpu().halted {
            break;
        }
        m.step();
    }
    assert!(m.cpu().halted);
    assert_eq!(m.cpu().cycles, 3_443);

    // Full NTSC Master System frame: 262 scanlines * 228 T-states = 59,736 T-states.
    let mut rom2 = vec![0x00u8; 32 * 1024];
    rom2[0] = 0x76;
    let mut m2 = Machine::new(SystemKind::MasterSystem, rom2, RamInit::Zero);
    assert_eq!(m2.run_frame(), CYCLES_PER_FRAME);
    assert_eq!(m2.vdp().frames(), 1);
}

#[test]
fn sms_video_timing_256x192_and_6bit_cram_drops_active_writes() {
    // Every VDP write in this test runs through the Z80 CPU on MachineBus (no direct vdp_mut writes):
    // 1. Active display (line 0): enable display + VBlank IRQ, write 2 VRAM bytes and 2 6-bit CRAM
    //    entries 18 T apart (< 29 T) -> 2nd of each is dropped and counted.
    // 2. IM 1 VBlank ISR (0x0038, line 192): writes 3 VRAM bytes at 0x0200, 6-bit CRAM entries
    //    0 (green [0, 255, 0]) and 1 (red [255, 0, 0]), and SAT terminator 0xD0 at 0x3F00, 18 T apart -> 0 drops.
    // 3. After VBlank ISR returns, Z80 polls V-counter port 0x7E until line 261 (0xFF, sprite prefetch)
    //    and writes 2 VRAM bytes 18 T apart -> 2nd is dropped and counted.
    // 4. Next frame renders all 192 active lines with CRAM entry 0 = green -> verify rendered 256x192 pixels.
    let mut rom = vec![0x00u8; 32 * 1024];
    let main_prog: &[u8] = &[
        0x31, 0xF0, 0xDF, // LD SP, 0xDFF0
        0x3E, 0xFF, 0xD3, 0xBF, 0x3E, 0x82, 0xD3, 0xBF, // reg 2 = 0xFF (nametable 0x3800)
        0x3E, 0xFF, 0xD3, 0xBF, 0x3E, 0x85, 0xD3, 0xBF, // reg 5 = 0xFF (SAT 0x3F00)
        0x3E, 0x60, 0xD3, 0xBF, 0x3E, 0x81, 0xD3,
        0xBF, // reg 1 = 0x60 (display ON + VBlank IRQ)
        0x3E, 0x00, 0xD3, 0xBF, 0x3E, 0x41, 0xD3, 0xBF, // VRAM 0x0100 write
        0x3E, 0xAA, 0xD3, 0xBE, // 1st active VRAM write succeeds
        0x3E, 0xBB, 0xD3, 0xBE, // 18 T later (< 29 T) -> dropped
        0x3E, 0x00, 0xD3, 0xBF, 0x3E, 0xC0, 0xD3, 0xBF, // CRAM entry 0
        0x3E, 0x30, 0xD3, 0xBE, // entry 0 = blue [0, 0, 255]
        0x3E, 0x0C, 0xD3, 0xBE, // entry 1 = green, 18 T later -> dropped
        0xED, 0x56, // IM 1
        0xFB, // EI
        0x76, // HALT (wakes on VBlank IRQ at line 192)
        0xF3, // DI (after VBlank ISR returns)
        // Poll V-counter (port 0x7E) until scanline 261 (NTSC v_counter = 261 - 6 = 0xFF)
        0xDB, 0x7E, // IN A, (0x7E)
        0xFE, 0xFF, // CP 0xFF
        0x20, 0xFA, // JR NZ, -6
        // Line 261 sprite prefetch: rapid 18-T VRAM writes must drop the 2nd write
        0x3E, 0x00, 0xD3, 0xBF, 0x3E, 0x43, 0xD3, 0xBF, // VRAM 0x0300 write
        0x3E, 0x44, 0xD3, 0xBE, // 1st write succeeds
        0x3E, 0x55, 0xD3, 0xBE, // 18 T later on line 261 -> dropped
        0x76, // HALT
    ];
    // Place main_prog at 0x0100 so 0x0038 ISR has plenty of room; 0x0000 jumps to 0x0100.
    rom[0x0000..0x0003].copy_from_slice(&[0xC3, 0x00, 0x01]);
    rom[0x0100..0x0100 + main_prog.len()].copy_from_slice(main_prog);

    let vblank_isr: &[u8] = &[
        0xDB, 0xBF, // IN A, (0xBF) (ack VDP status)
        0x3E, 0x00, 0xD3, 0xBF, 0x3E, 0x42, 0xD3, 0xBF, // VRAM 0x0200 write
        0x3E, 0x11, 0xD3, 0xBE, // VBlank write 1 (18 T spacing -> 0 drops)
        0x3E, 0x22, 0xD3, 0xBE, // VBlank write 2
        0x3E, 0x33, 0xD3, 0xBE, // VBlank write 3
        0x3E, 0x00, 0xD3, 0xBF, 0x3E, 0x7F, 0xD3, 0xBF, // VRAM 0x3F00 (SAT)
        0x3E, 0xD0, 0xD3, 0xBE, // SAT terminator 0xD0 (no sprites)
        0x3E, 0x00, 0xD3, 0xBF, 0x3E, 0xC0, 0xD3, 0xBF, // CRAM entry 0
        0x3E, 0x0C, 0xD3, 0xBE, // entry 0 = green [0, 255, 0]
        0x3E, 0x03, 0xD3, 0xBE, // entry 1 = red [255, 0, 0]
        0xFB, // EI
        0xED, 0x4D, // RETI
    ];
    rom[0x0038..0x0038 + vblank_isr.len()].copy_from_slice(vblank_isr);

    let mut m = Machine::new(SystemKind::MasterSystem, rom, RamInit::Zero);
    // Run until active display writes finish and CPU enters HALT waiting for VBlank.
    for _ in 0..80 {
        if m.cpu().halted {
            break;
        }
        m.step();
    }
    assert!(m.cpu().halted);
    assert_eq!(m.vdp().vram()[0x0100], 0xAA);
    assert_eq!(m.vdp().vram()[0x0101], 0x00);
    assert_eq!(m.vdp().cram_rgb24(0), [0, 0, 255]);
    assert_eq!(m.vdp().cram_rgb24(1), [0, 0, 0]);
    let drops_after_active = m.vdp().dropped_vram_writes();
    assert_eq!(drops_after_active, 2);

    // Finish frame 1: VBlank ISR runs at line 192 (0 drops), then line 261 drops 1 write, then HALT.
    m.run_frame();
    assert!(m.cpu().halted);
    assert_eq!(&m.vdp().vram()[0x0200..0x0203], &[0x11, 0x22, 0x33]);
    assert_eq!(m.vdp().cram_rgb24(0), [0, 255, 0]);
    assert_eq!(m.vdp().cram_rgb24(1), [255, 0, 0]);
    assert_eq!(m.vdp().vram()[0x0300], 0x44);
    assert_eq!(m.vdp().vram()[0x0301], 0x00);
    assert_eq!(m.vdp().dropped_vram_writes(), drops_after_active + 1);

    // Run frame 2 so all 192 active scanlines render with the VBlank-loaded 6-bit green CRAM entry 0.
    m.run_frame();
    let (w, h, pixels) = m.vdp().render_frame();
    assert_eq!((w, h), (256, 192));
    assert_eq!(pixels.len(), 256 * 192);
    assert_eq!(pixels[0], [0, 255, 0]);
    assert_eq!(pixels[256 * 192 - 1], [0, 255, 0]);
}

#[test]
fn sms_dirty_memory_patterns_ff_55_and_seeded() {
    let rom = vec![0x76u8; 32 * 1024];

    let m_ff = Machine::new(SystemKind::MasterSystem, rom.clone(), RamInit::AllFf);
    assert!(m_ff.mapper().work_ram().iter().all(|&b| b == 0xFF));
    assert!(m_ff.mapper().sram().iter().all(|&b| b == 0xFF));
    assert!(m_ff.vdp().vram().iter().all(|&b| b == 0xFF));
    assert!(m_ff.vdp().cram().iter().all(|&b| b == 0xFF));

    let m_55 = Machine::new(SystemKind::MasterSystem, rom.clone(), RamInit::Pattern55);
    assert!(m_55.mapper().work_ram().iter().all(|&b| b == 0x55));
    assert!(m_55.mapper().sram().iter().all(|&b| b == 0x55));
    assert!(m_55.vdp().vram().iter().all(|&b| b == 0x55));
    assert!(m_55.vdp().cram().iter().all(|&b| b == 0x55));

    let m_seed = Machine::new(SystemKind::MasterSystem, rom, RamInit::Seeded(0xDEAD_BEEF));
    let w0 = m_seed.mapper().work_ram()[0];
    let s0 = m_seed.mapper().sram()[0];
    let v0 = m_seed.vdp().vram()[0];
    let c0 = m_seed.vdp().cram()[0];
    assert!(m_seed.mapper().work_ram().iter().any(|&b| b != w0));
    assert!(m_seed.mapper().sram().iter().any(|&b| b != s0));
    assert!(m_seed.vdp().vram().iter().any(|&b| b != v0));
    assert!(m_seed.vdp().cram().iter().any(|&b| b != c0));
}

#[test]
fn sms_trap_rst30_coexists_with_im1_vblank_irq_and_pause_nmi() {
    // 0x0000: JP 0x0100
    // 0x0100: LD SP, 0xDFF0; XOR A; LD (0xC002), A; LD (0xC003), A;
    //         reg 1 = 0x60 (display ON + VBlank IRQ); IM 1; EI; NOP; HALT (waits for VBlank IRQ);
    //         RST 0x30 (at 0x0118 -> return PC 0x0119)
    // 0x0030 (runtime trap vector): DI; LD A, 0xEE; LD (0xC000), A; HALT; JR -3 (trap loop)
    // 0x0038 (IM 1 VBlank ISR): IN A, (0xBF); LD HL, 0xC002; INC (HL); EI; RETI
    // 0x0066 (SMS Pause NMI): LD HL, 0xC003; INC (HL); RETN
    let mut rom = vec![0x00u8; 32 * 1024];
    rom[0x0000..0x0003].copy_from_slice(&[0xC3, 0x00, 0x01]);
    rom[0x0100..0x011A].copy_from_slice(&[
        0x31, 0xF0, 0xDF, // LD SP, 0xDFF0
        0xAF, // XOR A
        0x32, 0x02, 0xC0, // LD (0xC002), A (vblank counter = 0)
        0x32, 0x03, 0xC0, // LD (0xC003), A (pause NMI counter = 0)
        0x3E, 0x60, 0xD3, 0xBF, // reg 1 = 0x60 (display ON + VBlank IRQ enable)
        0x3E, 0x81, 0xD3, 0xBF, // commit reg 1
        0xED, 0x56, // IM 1
        0xFB, // EI
        0x00, // NOP
        0x76, // HALT (wakes on VBlank IRQ at 0x0038)
        0xF7, // RST 0x30 (at 0x0117, return PC = 0x0118)
        0x00, // NOP
        0x00, // NOP
    ]);
    // 0x0030 (8-byte RST 0x30 slot): JP 0x0200 -> looping trap handler at 0x0200
    rom[0x0030..0x0033].copy_from_slice(&[0xC3, 0x00, 0x02]);
    rom[0x0200..0x0209].copy_from_slice(&[
        0xF3, // DI
        0x3E, 0xEE, // LD A, 0xEE
        0x32, 0x00, 0xC0, // LD (0xC000), A
        0x76, // HALT (0x0206)
        0x18, 0xFD, // JR -3 -> loops back to HALT at 0x0206 even if Pause NMI wakes HALT
    ]);
    rom[0x0038..0x0041].copy_from_slice(&[
        0xDB, 0xBF, // IN A, (0xBF)
        0x21, 0x02, 0xC0, // LD HL, 0xC002
        0x34, // INC (HL)
        0xFB, // EI
        0xED, 0x4D, // RETI
    ]);
    rom[0x0066..0x006C].copy_from_slice(&[
        0x21, 0x03, 0xC0, // LD HL, 0xC003
        0x34, // INC (HL)
        0xED, 0x45, // RETN
    ]);

    let mut m = Machine::new(SystemKind::MasterSystem, rom, RamInit::AllFf);
    // Step until EI has executed (PC at NOP 0x0115), then fire Pause NMI before HALT.
    for _ in 0..16 {
        if m.cpu().pc == 0x0115 {
            break;
        }
        m.step();
    }
    assert_eq!(m.cpu().pc, 0x0115);
    m.io_mut().sms_pause_nmi = true;
    m.step(); // executes NOP (completing EI delay), then services Pause NMI at 0x0066
    assert_eq!(m.cpu().pc, 0x0066);

    // Finish frame: Pause NMI returns to HALT (0x0116), VBlank IRQ wakes HALT via 0x0038,
    // returns to RST 0x30 (0x0117), enters the trap loop at 0x0030, and halts with DI.
    m.run_frame();
    assert_eq!(m.mapper().read(0xC003), 1); // Pause NMI at 0x0066 ran
    assert_eq!(m.mapper().read(0xC002), 1); // IM 1 VBlank ISR at 0x0038 ran
    assert_eq!(m.mapper().read(0xC000), 0xEE); // RST 0x30 trap handler ran without emulator interception
    assert!(!m.cpu().iff1);
    assert!(m.cpu().halted);
    assert_eq!(m.cpu().sp, 0xDFEE);
    assert_eq!(
        u16::from_le_bytes([m.mapper().read(0xDFEE), m.mapper().read(0xDFEF)]),
        0x0118
    );

    // Trigger a second Pause NMI while trapped: must loop back to HALT and never fall through to 0x0038.
    m.io_mut().sms_pause_nmi = true;
    for _ in 0..10 {
        m.step();
    }
    assert_eq!(m.mapper().read(0xC003), 2);
    assert_eq!(m.mapper().read(0xC002), 1);
    assert!(m.cpu().halted);
    assert_eq!(m.cpu().pc, 0x0207);
}
