use sega8_hw::machine::Machine;
use sega8_hw::mapper::RamInit;
use sega8_hw::vdp::{CYCLES_PER_FRAME, CYCLES_PER_LINE, SystemKind};

#[test]
fn known_loop_takes_documented_tstates_and_frame_budget() {
    // 256-iteration DJNZ (7 + 255*13 + 8 = 3,330 T) + LDIR 4 bytes (10+10+10 + 21*3+16 = 109 T) + HALT (4 T) = 3,443 T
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
    let mut m = Machine::new(SystemKind::GameGear, rom, RamInit::Zero);
    for _ in 0..320 {
        if m.cpu().halted {
            break;
        }
        m.step();
    }
    assert!(m.cpu().halted);
    assert_eq!(m.cpu().cycles, 3_443);

    // Step one complete VDP frame from reset and check exact 59,736 T-states (262 * 228).
    let mut rom2 = vec![0x00u8; 32 * 1024];
    rom2[0] = 0x76;
    let mut m2 = Machine::new(SystemKind::GameGear, rom2, RamInit::Zero);
    let cycles = m2.run_frame();
    assert_eq!(cycles, CYCLES_PER_FRAME);
    assert_eq!(m2.vdp().frames(), 1);
}

#[test]
fn late_active_display_vram_write_is_dropped_and_counted() {
    // 1. Active display (line 0): enable display + VBlank IRQ, write 0xAA then 0xBB 18 T apart (< 29 T) -> 0xBB dropped!
    // 2. Also test active-display CRAM write < 29 T -> dropped!
    // 3. Wait for VBlank (line 192), write 3 bytes 18 T apart -> ALL 3 succeed!
    let mut rom = vec![0x00u8; 32 * 1024];
    rom[..32].copy_from_slice(&[
        0x3E, 0x40, 0xD3, 0xBF, // reg 1 = 0x40 (display ON)
        0x3E, 0x81, 0xD3, 0xBF, 0x3E, 0x00, 0xD3, 0xBF, // VRAM 0x0100 write
        0x3E, 0x41, 0xD3, 0xBF, 0x3E, 0xAA, 0xD3, 0xBE, // first write succeeds
        0x3E, 0xBB, 0xD3, 0xBE, // 18 T later (< 29 T) -> dropped!
        0x3E, 0x00, 0xD3, 0xBF, // CRAM index 0
        0x3E, 0xC0, 0xD3, 0xBF,
    ]);
    rom[32..41].copy_from_slice(&[
        0x3E, 0xFF, 0xD3, 0xBE, // CRAM lo
        0x3E, 0x0F, 0xD3, 0xBE, // 18 T later (< 29 T) -> CRAM commit dropped!
        0x76, // HALT
    ]);

    let mut m = Machine::new(SystemKind::GameGear, rom, RamInit::Zero);
    for _ in 0..40 {
        if m.cpu().halted {
            break;
        }
        m.step();
    }
    assert!(m.cpu().halted);
    assert_eq!(m.vdp().vram()[0x0100], 0xAA);
    assert_eq!(m.vdp().vram()[0x0101], 0x00);
    assert_eq!(m.vdp().cram_rgb24(0), [0, 0, 0]);
    assert!(m.vdp().dropped_vram_writes() >= 2);

    // Advance into safe VBlank (line 192): rapid 16-T writes MUST succeed (proving VBlank is open).
    let drops_before = m.vdp().dropped_vram_writes();
    while m.vdp().line() < 192 {
        m.step();
    }
    let t0 = m.cpu().cycles;
    m.vdp_mut().write_control(0x00);
    m.vdp_mut().write_control(0x42); // VRAM 0x0200
    m.vdp_mut().write_data(0x11, t0);
    m.vdp_mut().write_data(0x22, t0 + 16);
    m.vdp_mut().write_data(0x33, t0 + 32);
    assert_eq!(&m.vdp().vram()[0x0200..0x0203], &[0x11, 0x22, 0x33]);
    assert_eq!(m.vdp().dropped_vram_writes(), drops_before);

    // Advance to line 261 (sprite prefetch line): rapid 16-T write MUST be dropped again!
    while m.vdp().line() < 261 {
        m.vdp_mut().tick(CYCLES_PER_LINE);
    }
    let t1 = t0 + 10_000;
    m.vdp_mut().write_data(0x44, t1);
    m.vdp_mut().write_data(0x55, t1 + 16);
    assert_eq!(m.vdp().dropped_vram_writes(), drops_before + 1);
}

#[test]
fn dirty_memory_patterns_power_on_ff_55_and_seeded() {
    let rom = vec![0x76u8; 32 * 1024];

    let m_ff = Machine::new(SystemKind::GameGear, rom.clone(), RamInit::AllFf);
    assert!(m_ff.mapper().work_ram().iter().all(|&b| b == 0xFF));
    assert!(m_ff.mapper().sram().iter().all(|&b| b == 0xFF));
    assert!(m_ff.vdp().vram().iter().all(|&b| b == 0xFF));
    assert!(m_ff.vdp().cram().iter().all(|&b| b == 0xFF));

    let m_55 = Machine::new(SystemKind::GameGear, rom.clone(), RamInit::Pattern55);
    assert!(m_55.mapper().work_ram().iter().all(|&b| b == 0x55));
    assert!(m_55.mapper().sram().iter().all(|&b| b == 0x55));
    assert!(m_55.vdp().vram().iter().all(|&b| b == 0x55));
    assert!(m_55.vdp().cram().iter().all(|&b| b == 0x55));

    let m_seed = Machine::new(SystemKind::MasterSystem, rom, RamInit::Seeded(0xCAFE_BABE));
    let w0 = m_seed.mapper().work_ram()[0];
    let s0 = m_seed.mapper().sram()[0];
    let v0 = m_seed.vdp().vram()[0];
    let c0 = m_seed.vdp().cram()[0];
    // Verify non-constant seeded entropy across Work RAM, SRAM, VRAM, and CRAM
    assert!(m_seed.mapper().work_ram().iter().any(|&b| b != w0));
    assert!(m_seed.mapper().sram().iter().any(|&b| b != s0));
    assert!(m_seed.vdp().vram().iter().any(|&b| b != v0));
    assert!(m_seed.vdp().cram().iter().any(|&b| b != c0));
}

#[test]
fn trap_follows_program_rst_vector_and_never_halts_emulator() {
    // 0x0000: LD SP, 0xDFF0; LD A, 0x11; RST 0x38 (at 0x0005, return PC = 0x0006); NOP
    // 0x0038 (program's own trap vector): LD A, 0xEE; LD (0xC000), A; HALT
    let mut rom = vec![0x00u8; 32 * 1024];
    rom[0x0000..0x0007].copy_from_slice(&[0x31, 0xF0, 0xDF, 0x3E, 0x11, 0xFF, 0x00]);
    rom[0x0038..0x003E].copy_from_slice(&[0x3E, 0xEE, 0x32, 0x00, 0xC0, 0x76]);

    let mut m = Machine::new(SystemKind::GameGear, rom, RamInit::AllFf);
    m.step(); // LD SP, 0xDFF0
    m.step(); // LD A, 0x11
    m.step(); // RST 0x38 -> jumps to 0x0038, pushes return PC 0x0006 to 0xDFEE..0xDFF0
    assert!(!m.cpu().halted);
    assert_eq!(m.cpu().pc, 0x0038);
    assert_eq!(m.cpu().sp, 0xDFEE);
    assert_eq!(
        u16::from_le_bytes([m.mapper().read(0xDFEE), m.mapper().read(0xDFEF)]),
        0x0006
    );
    for _ in 0..8 {
        if m.cpu().halted {
            break;
        }
        m.step();
    }
    assert!(m.cpu().halted);
    assert_eq!(m.cpu().a, 0xEE);
    assert_eq!(m.mapper().read(0xC000), 0xEE);
}
