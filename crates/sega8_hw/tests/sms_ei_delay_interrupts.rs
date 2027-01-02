use sega8_hw::machine::Machine;
use sega8_hw::mapper::RamInit;
use sega8_hw::vdp::SystemKind;

/// `EI` holds back only the maskable interrupt. The pause button's NMI comes right after it,
/// finds interrupts already on, and `RETN` gives that state back.
#[test]
fn the_pause_nmi_comes_right_after_ei_and_retn_turns_interrupts_on_again() {
    let mut rom = vec![0x00u8; 32 * 1024];
    // LD SP, 0xDFF0; EI; LD A, 0x42; HALT
    rom[..7].copy_from_slice(&[0x31, 0xF0, 0xDF, 0xFB, 0x3E, 0x42, 0x76]);
    // NOP; NOP; RETN
    rom[0x66..0x6A].copy_from_slice(&[0x00, 0x00, 0xED, 0x45]);
    let mut m = Machine::new(SystemKind::MasterSystem, rom, RamInit::Zero);
    m.step();
    m.io_mut().sms_pause_nmi = true;
    m.step(); // EI, then the NMI
    assert_eq!(m.cpu().pc, 0x0066);
    for _ in 0..2 {
        assert!(!m.cpu().iff1, "interrupts must stay off in the handler");
        m.step();
    }
    m.step(); // RETN
    assert_eq!(m.cpu().pc, 0x0004);
    assert!(m.cpu().iff1, "RETN must give back what EI turned on");
}

#[test]
fn ei_delays_im1_irq_by_one_instruction_even_when_iff1_already_enabled() {
    // Enable VBlank IRQ pending at line 192 with IFF1 already true, then execute EI; LD A, 0x77.
    let mut rom = vec![0x00u8; 32 * 1024];
    rom[0x0000..0x000A].copy_from_slice(&[
        0x31, 0xF0, 0xDF, // LD SP, 0xDFF0
        0xED, 0x56, // IM 1
        0xFB, // EI (0x0005)
        0x3E, 0x77, // LD A, 0x77 (0x0006..0x0008)
        0x00, // NOP (0x0008)
        0x76, // HALT
    ]);
    rom[0x0038..0x003C].copy_from_slice(&[
        0xDB, 0xBF, // IN A, (0xBF)
        0xFB, // EI
        0xC9, // RET
    ]);

    let mut m = Machine::new(SystemKind::MasterSystem, rom, RamInit::Zero);
    // Enable VDP VBlank IRQ and advance VDP to line 192 so irq_pending() is true before EI runs.
    m.vdp_mut().write_control(0x60);
    m.vdp_mut().write_control(0x81);
    while !m.vdp().irq_pending() {
        m.vdp_mut().tick(228);
    }
    assert!(m.vdp().irq_pending());

    m.step(); // LD SP, 0xDFF0
    m.step(); // IM 1
    // Simulate IFF1 already true when EI executes (e.g. EI; RET / EI; LD A, 0x77).
    m.cpu_mut().iff1 = true;
    m.cpu_mut().iff2 = true;
    assert_eq!(m.cpu().pc, 0x0005);

    m.step(); // EI -> must suppress IRQ for the next instruction (LD A, 0x77)
    assert_eq!(m.cpu().pc, 0x0006);

    m.step(); // LD A, 0x77 executes, then IRQ fires to 0x0038
    assert_eq!(m.cpu().a, 0x77);
    assert_eq!(m.cpu().pc, 0x0038);
}
