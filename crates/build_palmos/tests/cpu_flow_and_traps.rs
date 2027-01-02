use build_palmos::m68k::{Bus, Cpu, MemoryInit, RamBus, VEC_LINE_A, VEC_TRAP_BASE};

fn run_program(words: &[u16], max_steps: usize) -> (Cpu, RamBus) {
    let mut bus = RamBus::new(0x4000, MemoryInit::Fill(0x55));
    bus.write_u32(0, 0x0000_3000).unwrap();
    bus.write_u32(4, 0x0000_1000).unwrap();
    for (i, &w) in words.iter().enumerate() {
        bus.write_u16(0x1000 + (i as u32) * 2, w).unwrap();
    }
    let mut cpu = Cpu::reset(&mut bus).unwrap();
    for _ in 0..max_steps {
        if cpu.halted {
            break;
        }
        cpu.step(&mut bus);
    }
    (cpu, bus)
}

#[test]
fn bsr_link_unlk_rts_and_dbf_loop_count_exact_cycles() {
    // 0x1000: MOVEQ #0, D0          (0x7000) [4]
    // 0x1002: MOVEQ #9, D1          (0x7209) [4]  -> 10 iterations (9..0)
    // 0x1004: ADDQ.L #3, D0         (0x5680) [8]
    // 0x1006: DBF D1, -4            (0x51C9, 0xFFFC) [10 * 9 + 14 = 104]
    // 0x100A: BSR.S +4              (0x6104) -> 0x1010 [18]
    // 0x100C: STOP #$2700           (0x4E72, 0x2700) [4]
    // 0x1010: LINK A6, #-8          (0x4E56, 0xFFF8) [16]
    // 0x1014: ADDQ.L #1, D0         (0x5280) [8]
    // 0x1016: UNLK A6               (0x4E5E) [12]
    // 0x1018: RTS                   (0x4E75) [16]
    let (cpu, _) = run_program(
        &[
            0x7000, 0x7209, 0x5680, 0x51C9, 0xFFFC, 0x6104, 0x4E72, 0x2700, 0x4E56, 0xFFF8, 0x5280,
            0x4E5E, 0x4E75,
        ],
        64,
    );
    assert!(cpu.halted);
    assert_eq!(cpu.d[0], 31, "10 * 3 + 1 from subroutine");
    assert_eq!(cpu.a[7], 0x3000, "stack balanced after BSR/LINK/UNLK/RTS");
    // 4 + 4 + 10*8 + (9*10 + 14) + 18 + 16 + 8 + 12 + 16 + 4 = 266 cycles.
    assert_eq!(cpu.cycles, 266);
}

#[test]
fn scc_and_conditional_branches_evaluate_signed_and_unsigned() {
    // MOVEQ #-1, D0 (0x70FF); MOVEQ #1, D1 (0x7201)
    // CMP.L D1, D0 (0xB081) -> -1 < 1 signed (LT=1), 0xFFFFFFFF > 1 unsigned (HI=1)
    // SLT D2 (0x5DC2) -> 0xFF; SHI D3 (0x52C3) -> 0xFF; SGT D4 (0x5EC4) -> 0x00
    // BLT.S +2 (0x6D02) -> skips MOVEQ #99, D5 (0x7A63)
    // MOVEQ #7, D5 (0x7A07)
    let (cpu, _) = run_program(
        &[
            0x70FF, 0x7201, 0xB081, 0x5DC2, 0x52C3, 0x5EC4, 0x6D02, 0x7A63, 0x7A07,
        ],
        8,
    );
    assert_eq!(cpu.d[2] & 0xFF, 0xFF);
    assert_eq!(cpu.d[3] & 0xFF, 0xFF);
    assert_eq!(cpu.d[4] & 0xFF, 0x00);
    assert_eq!(cpu.d[5], 7);
}

#[test]
fn trap_and_line_a_systrap_follow_vectors_and_return_via_rte() {
    let mut bus = RamBus::new(0x4000, MemoryInit::Fill(0x55));
    bus.write_u32(0, 0x0000_3000).unwrap();
    bus.write_u32(4, 0x0000_1000).unwrap();
    // Vector 32 (TRAP #0) -> 0x2000; Vector 10 (Line-A Palm OS SysTrap) -> 0x2100.
    bus.write_u32(u32::from(VEC_TRAP_BASE) * 4, 0x0000_2000)
        .unwrap();
    bus.write_u32(u32::from(VEC_LINE_A) * 4, 0x0000_2100)
        .unwrap();

    // Main at 0x1000: TRAP #0 (0x4E40); 0xA123 (Line-A SysTrap); STOP #$2700 (0x4E72, 0x2700)
    bus.write_u16(0x1000, 0x4E40).unwrap();
    bus.write_u16(0x1002, 0xA123).unwrap();
    bus.write_u16(0x1004, 0x4E72).unwrap();
    bus.write_u16(0x1006, 0x2700).unwrap();

    // TRAP #0 handler at 0x2000: MOVEQ #11, D0 (0x700B); RTE (0x4E73)
    bus.write_u16(0x2000, 0x700B).unwrap();
    bus.write_u16(0x2002, 0x4E73).unwrap();

    // Line-A handler at 0x2100:
    //   MOVEA.L 2(A7), A0 (0x206F, 0x0002) -> faulting PC (0x1002)
    //   MOVE.W (A0)+, D1  (0x3218)         -> reads 0xA123, advances A0 to 0x1004
    //   MOVE.L A0, 2(A7)  (0x2F48, 0x0002) -> updates return PC past A-line word
    //   RTE               (0x4E73)
    bus.write_u16(0x2100, 0x206F).unwrap();
    bus.write_u16(0x2102, 0x0002).unwrap();
    bus.write_u16(0x2104, 0x3218).unwrap();
    bus.write_u16(0x2106, 0x2F48).unwrap();
    bus.write_u16(0x2108, 0x0002).unwrap();
    bus.write_u16(0x210A, 0x4E73).unwrap();

    let mut cpu = Cpu::reset(&mut bus).unwrap();
    for _ in 0..16 {
        if cpu.halted {
            break;
        }
        cpu.step(&mut bus);
    }
    assert!(cpu.halted);
    assert_eq!(cpu.d[0], 11, "TRAP #0 handler ran");
    assert_eq!(
        cpu.d[1] & 0xFFFF,
        0xA123,
        "Line-A handler read SysTrap word"
    );
    assert_eq!(cpu.a[7], 0x3000, "SSP restored after both RTEs");
}
