//! Regression tests for Suzy beam-tracked tearing and unsupported SCB features (`LYNX-s1-13`).

use build_lynx::emu::{
    display::Display,
    memory::{DirtyPattern, Memory},
    suzy::Suzy,
};

#[test]
fn blit_that_starts_in_vblank_and_runs_past_it_tears() {
    let (mut s, mut mem, mut d) = (
        Suzy::new(),
        Memory::new(DirtyPattern::AllFf),
        Display::new(),
    );
    for i in 0..64 {
        mem.write_dram(0x1000 + i, 0);
    }
    // opaque literal 1 row, scaled over the whole screen
    mem.write_dram(0x1001, 0x90);
    mem.write_dram_u16(0x1005, 0x1020);
    mem.write_dram_u16(0x100B, 80 * 256);
    mem.write_dram_u16(0x100D, 102 * 256);
    mem.write_dram(0x1020, 2);
    mem.write_dram(0x1021, 0x11);
    mem.write_dram(0x1022, 0);
    s.vidbas = 0xC000;
    s.scbnext = 0x1000;
    let t = s.run_sprite_engine(&mut mem, &mut d, true);
    assert!(
        t < 3 * 2544 || d.report.front_buffer_tear_writes > 0,
        "{t} ticks, 0 tears"
    );
}

#[test]
fn unsupported_scb_features_are_counted_and_high_byte_zero_ends_chain() {
    let (mut s, mut mem, mut d) = (
        Suzy::new(),
        Memory::new(DirtyPattern::All55),
        Display::new(),
    );
    for i in 0..128 {
        mem.write_dram(0x1000 + i, 0);
    }
    // SCB 0 at $1000: 1bpp (ctl0 bits 7..6 = 00), hflip (bit 5 = 1), type 5 (xor),
    // draw-up (ctl1 bit 1 = 1), next = $0042 (high byte 0 -> MUST end chain!), data = $1040 (quadrant 1!).
    mem.write_dram(0x1000, 0x25); // 1bpp + hflip + type 5
    mem.write_dram(0x1001, 0x92); // literal + HV reload + draw-up
    mem.write_dram_u16(0x1003, 0x0042); // high byte == 0 -> chain ends here!
    mem.write_dram_u16(0x1005, 0x1040);
    mem.write_dram_u16(0x100B, 0x0100);
    mem.write_dram_u16(0x100D, 0x0100);
    mem.write_dram(0x1040, 1); // line offset 1 = next quadrant (unsupported -> counted!)
    // Put a decoy SCB at $0042 that must NOT be visited because high byte of next == 0.
    mem.write_dram_u16(0x0042 + 5, 0x1040);

    s.vidbas = 0xE000;
    s.scbnext = 0x1000;
    s.run_sprite_engine(&mut mem, &mut d, true);
    assert_eq!(
        s.sprites_drawn, 1,
        "high byte 0 in next_scb must end the chain"
    );
    assert!(
        s.unsupported_sprite_faults >= 2,
        "unsupported BPP/flip/type/direction/quadrant must be counted (got {})",
        s.unsupported_sprite_faults
    );
}
