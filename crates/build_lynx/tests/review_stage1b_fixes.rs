//! Regression tests for Stage 1b review findings (`LYNX-s1-17`):
//! - Interrupts wake `CPUSLEEP` while sprites are still drawing and cc65's sleep loop completes all sprites
//! - Missing `SDONEACK` prevents the next `CPUSLEEP` (or is counted as a fault)
//! - An interrupt arriving between `SPRGO` and `CPUSLEEP` is not counted as a fault
//! - `SUZYBUSEN` starts `false` on reset and missing `SPRINIT` (`$F3`) is counted
//! - Blit starting late in VBlank flags front-buffer tearing when it spills into active display
//! - `MATHH`/`MATHF` low-byte writes clear high bytes, `busy_read_faults` increments on busy reads,
//!   stretch/tilt SCBs (`reload >= 2`) are counted, and 4 KB cartridge pages / `SYSCTL1` reset hold work

use build_lynx::emu::{
    display::Display,
    io::Cartridge,
    machine::LynxMachine,
    memory::{DirtyPattern, Memory},
    suzy::Suzy,
};

/// One sprite of 40x20 pixels (about 3,400 ticks), vectors in RAM, handler at $0300 that
/// clears timer 1 and counts in $30, and timer 1 set to run out once after `us` microseconds.
fn machine(code: &[u8], us: u8) -> LynxMachine {
    let mut m = LynxMachine::new(DirtyPattern::AllFf);
    m.mikey.configure_60hz();
    let mut p = vec![
        0xA9, 0x08, 0x8D, 0xF9, 0xFF, 0xA9, 0x00, 0x8D, 0xFE, 0xFF, 0xA9, 0x03, 0x8D, 0xFF, 0xFF,
        0xA9, 0x01, 0x8D, 0x90, 0xFC, 0x58, // SUZYBUSEN = 1, CLI
    ];
    p.extend_from_slice(code);
    for (i, &b) in p.iter().enumerate() {
        m.mem.write_dram(0x0200 + i as u16, b);
    }
    for (i, &b) in [0xA9, 0x02, 0x8D, 0x80, 0xFD, 0xE6, 0x30, 0x40]
        .iter()
        .enumerate()
    {
        m.mem.write_dram(0x0300 + i as u16, b);
    }
    for i in 0..32 {
        m.mem.write_dram(0x1000 + i, 0);
    }
    m.mem.write_dram(0x30, 0);
    m.mem.write_dram(0x1000, 0xC0);
    m.mem.write_dram(0x1001, 0x90);
    m.mem.write_dram_u16(0x1005, 0x1020);
    m.mem.write_dram_u16(0x100B, 20 * 256);
    m.mem.write_dram_u16(0x100D, 20 * 256);
    m.mem.write_dram(0x1020, 2);
    m.mem.write_dram(0x1021, 0x11);
    m.mem.write_dram(0x1022, 0);
    m.suzy.vidbas = 0xE000;
    m.suzy.scbnext = 0x1000;
    m.cpu.pc = 0x0200;
    m.cpu.sp = 0xFD;
    m.mikey.write_reg(0xFD04, us);
    m.mikey.write_reg(0xFD06, us);
    m.mikey.write_reg(0xFD05, 0x88);
    m
}

const GO: [u8; 5] = [0xA9, 0x01, 0x8D, 0x91, 0xFC];

#[test]
fn an_interrupt_wakes_the_cpu_before_the_sprites_are_done() {
    let mut code = GO.to_vec();
    code.extend_from_slice(&[0x9C, 0x90, 0xFD, 0x9C, 0x91, 0xFD, 0xEA]);
    let mut m = machine(&code, 60);
    for _ in 0..1_000 {
        if m.cpu.pc == 0x0300 {
            break;
        }
        m.step();
    }
    assert_eq!(m.cpu.pc, 0x0300);
    assert!(
        m.suzy.sprite_busy_ticks > 0,
        "the handler ran only after the sprites"
    );
}

#[test]
fn the_loop_of_cc65_waits_for_all_sprites() {
    // stz SDONEACK; L: stz CPUSLEEP; lda SPRSYS; lsr; bcs L; stz SDONEACK; nop
    let mut code = GO.to_vec();
    code.extend_from_slice(&[
        0x9C, 0x90, 0xFD, 0x9C, 0x91, 0xFD, 0xAD, 0x92, 0xFC, 0x4A, 0xB0, 0xF7, 0x9C, 0x90, 0xFD,
        0xEA,
    ]);
    let mut m = machine(&code, 60);
    let end = 0x0200 + 21 + code.len() as u16 - 1;
    for _ in 0..3_000 {
        if m.cpu.pc == end {
            break;
        }
        m.step();
    }
    assert_eq!(m.cpu.pc, end);
    assert_eq!(m.suzy.sprite_busy_ticks, 0);
    assert_eq!(m.mem.read_dram(0x30), 1);
    assert_eq!(m.sprgo_without_sleep_faults, 0);
}

#[test]
fn without_sdoneack_the_cpu_does_not_sleep_or_it_is_counted() {
    // Two sprite runs; the first is never acknowledged.
    let mut code = GO.to_vec();
    code.extend_from_slice(&[0x9C, 0x91, 0xFD]);
    code.extend_from_slice(&GO);
    code.extend_from_slice(&[0x9C, 0x91, 0xFD, 0xEA]);
    let mut m = machine(&code, 255);
    let end = 0x0200 + 21 + code.len() as u16 - 1;
    for _ in 0..3_000 {
        if m.cpu.pc == end {
            break;
        }
        m.step();
    }
    assert!(
        m.suzy.sprite_busy_ticks > 0 || m.sprgo_without_sleep_faults > 0,
        "slept twice without SDONEACK, and nothing was counted"
    );
}

#[test]
fn an_interrupt_between_go_and_sleep_is_no_fault() {
    let mut code = GO.to_vec();
    code.extend_from_slice(&[0x9C, 0x90, 0xFD, 0x9C, 0x91, 0xFD, 0xEA]);
    for us in 1..60 {
        let mut m = machine(&code, us);
        for _ in 0..200 {
            m.step();
            if m.cpu.pc == 0x0200 + 21 + code.len() as u16 - 1 {
                break;
            }
        }
        assert_eq!(m.sprgo_without_sleep_faults, 0, "timer {us}");
    }
}

#[test]
fn suzy_has_no_bus_until_the_program_turns_it_on() {
    let mut m = machine(&[], 255);
    assert!(!m.suzy.write_reg(0xFC91, 1));
}

#[test]
fn blit_starting_late_in_vblank_flags_tearing() {
    // Advance Mikey to vcount == 102 with ~976 ticks left in VBlank, then run a ~3,400-tick
    // front-buffer blit ($C000) via SPRGO; it spills ~2,400 ticks into active display and must tear.
    let mut code = GO.to_vec();
    code.extend_from_slice(&[0x9C, 0x90, 0xFD, 0x9C, 0x91, 0xFD, 0xEA]);
    let mut m = machine(&code, 255);
    m.suzy.vidbas = 0xC000;
    m.mikey.write_reg(0xFD0A, 102); // Last line of VBlank
    m.mikey.write_reg(0xFD02, 60); // ~976 ticks left before scanline 0
    for _ in 0..20 {
        m.step();
    }
    assert!(
        m.display.report.front_buffer_tear_writes > 0,
        "3,400-tick front-buffer blit with ~976 VBlank ticks left must flag tearing"
    );
}

#[test]
fn suzy_sprinit_math_low_clear_busy_read_and_stretch_scb_faults() {
    let mut s = Suzy::new();
    // SUZYBUSEN starts false; enabling it without SPRINIT = $F3 counts missing_sprinit_faults.
    assert!(!s.write_reg(0xFC91, 0x01));
    s.write_reg(0xFC90, 0x01);
    assert!(s.write_reg(0xFC91, 0x01));
    assert_eq!(s.missing_sprinit_faults, 1);
    s.write_reg(0xFC83, 0xF3);
    assert!(s.write_reg(0xFC91, 0x01));
    assert_eq!(s.missing_sprinit_faults, 1);

    // MATHH ($FC60) clears MATHG ($FC61); MATHF ($FC62) clears MATHE ($FC63).
    s.math_e_h = 0x1234_5678;
    s.write_reg(0xFC60, 0xAA);
    assert_eq!(
        s.math_e_h & 0xFFFF,
        0x00AA,
        "writing MATHH must clear MATHG"
    );
    s.write_reg(0xFC62, 0xBB);
    assert_eq!(s.math_e_h >> 16, 0x00BB, "writing MATHF must clear MATHE");

    // Busy math read via bus returns 0xFF and increments busy_read_faults.
    s.write_reg(0xFC52, 5);
    s.write_reg(0xFC53, 0);
    s.write_reg(0xFC54, 3);
    s.write_reg(0xFC55, 0);
    assert_eq!(s.read_reg_bus(0xFC60), 0xFF);
    assert_eq!(s.busy_read_faults, 1);

    // Stretch/tilt SCB (reload == 2) is counted in unsupported_sprite_faults.
    let mut mem = Memory::new(DirtyPattern::All55);
    let mut disp = Display::new();
    for i in 0..48 {
        mem.write_dram(0x1000 + i, 0);
    }
    mem.write_dram(0x1000, 0xC4); // 4bpp normal sprite
    mem.write_dram(0x1001, 0xA0); // reload = 2 (HV + stretch) + literal
    mem.write_dram_u16(0x1005, 0x1030);
    mem.write_dram(0x1030, 0);
    s.advance(100);
    s.vidbas = 0xE000;
    s.scbnext = 0x1000;
    s.run_sprite_engine(&mut mem, &mut disp, true);
    assert!(
        s.unsupported_sprite_faults >= 1,
        "reload == 2 (stretch) SCB must increment unsupported_sprite_faults"
    );
}

#[test]
fn cartridge_supports_4kb_pages_and_holds_reset_while_sysctl1_high() {
    let mut lnx = vec![0u8; 64 + 4096];
    lnx[0..4].copy_from_slice(b"LYNX");
    lnx[4..6].copy_from_slice(&4096u16.to_le_bytes());
    lnx[8..10].copy_from_slice(&1u16.to_le_bytes());
    lnx[64 + 3000] = 0x5A;

    let mut cart = Cartridge::from_lnx(&lnx).expect("valid 4KB-page .lnx");
    for _ in 0..3000 {
        let _ = cart.read_rcart0();
    }
    assert_eq!(
        cart.read_rcart0(),
        0x5A,
        "4,096-byte page must not truncate at 2,048"
    );

    // Holding SYSCTL1 bit 0 high keeps the address ripple counter reset at 0.
    cart.clock_address(0x01, 0x00);
    cart.write_rcart0();
    assert_eq!(
        cart.offset, 0,
        "offset must stay 0 while SYSCTL1 bit 0 is held high"
    );
}
