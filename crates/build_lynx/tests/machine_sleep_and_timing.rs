//! Regression tests for SPRGO/CPUSLEEP handshake, SPRGO-without-sleep fault, and DRAM refresh timing (`LYNX-s1-14`).

use build_lynx::emu::{machine::LynxMachine, memory::DirtyPattern};

fn machine(code: &[u8]) -> LynxMachine {
    let mut m = LynxMachine::new(DirtyPattern::AllFf);
    m.mikey.configure_60hz();
    for (i, b) in code.iter().enumerate() {
        m.mem.write_dram(0x0200 + i as u16, *b);
    }
    m.cpu.pc = 0x0200;
    m.cpu.sp = 0xFD;
    // one sprite without data, so the blit is short
    for i in 0..32 {
        m.mem.write_dram(0x1000 + i, 0);
    }
    m.suzy.write_reg(0xFC90, 1);
    m.suzy.scbnext = 0x1000;
    m
}

fn ticks_to(m: &mut LynxMachine, pc: u16) -> u64 {
    let t = m.cpu.master_ticks;
    while m.cpu.pc != pc && m.cpu.master_ticks - t < 2_000_000 {
        m.step();
    }
    m.cpu.master_ticks - t
}

#[test]
fn sleep_after_sprite_go_ends_with_the_sprites() {
    // LDA #1; STA $FC91; STZ $FD91; NOP
    let mut m = machine(&[0xA9, 1, 0x8D, 0x91, 0xFC, 0x9C, 0x91, 0xFD, 0xEA, 0xEA]);
    let t = ticks_to(&mut m, 0x0209);
    assert!(t < 3_000, "woke after {t} ticks");
    assert_eq!(m.sprgo_without_sleep_faults, 0);
}

#[test]
fn sprite_go_without_sleep_does_not_stop_the_cpu() {
    let mut m = machine(&[0xA9, 1, 0x8D, 0x91, 0xFC, 0xEA, 0xEA, 0xEA]);
    while m.cpu.pc != 0x0205 {
        m.step();
    }
    let busy = m.suzy.sprite_busy_ticks;
    m.step();
    assert!(
        busy > 0 && m.cpu.pc == 0x0206,
        "busy {busy}, pc {:04x}",
        m.cpu.pc
    );
    assert_eq!(
        m.sprgo_without_sleep_faults, 1,
        "executing past SPRGO without CPUSLEEP must be counted as a fault"
    );
}

#[test]
fn refresh_takes_time_from_the_program() {
    let mut m = machine(&[0x80, 0xFE]); // BRA self
    for _ in 0..50_000 {
        m.step();
    }
    assert_eq!(m.cpu.master_ticks, m.mikey.total_ticks);
    assert!(m.mikey.dram_refresh_ticks > 0);
}
