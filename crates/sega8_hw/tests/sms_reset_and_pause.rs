use sega8_hw::io::IoPorts;
use sega8_hw::machine::Machine;
use sega8_hw::mapper::RamInit;
use sega8_hw::vdp::SystemKind;

#[test]
fn sms1_reset_button_reads_active_low_on_port_dd_bit_4() {
    let mut io = IoPorts::new();
    assert!(!io.sms_reset);
    assert_eq!(io.read_dd(), 0xFF);

    io.sms_reset = true;
    assert_eq!(io.read_dd(), 0xEF);

    // Must combine cleanly with Player 2 buttons on bits 0..3 without disturbing bits 5..7.
    io.p2.left = true;
    io.p2.btn2 = true;
    assert_eq!(io.read_dd(), 0xE6);

    io.sms_reset = false;
    assert_eq!(io.read_dd(), 0xF6);
}

#[test]
fn sms_machine_reads_reset_port_dd_and_services_pause_nmi_at_0066() {
    // 0x0000: LD SP, 0xDFF0; IN A, (0xDD); LD (0xC000), A; NOP; HALT
    // 0x0066 (NMI Pause vector): LD A, 0xA5; LD (0xC001), A; RETN
    let mut rom = vec![0x00u8; 32 * 1024];
    rom[0x0000..0x000A].copy_from_slice(&[
        0x31, 0xF0, 0xDF, // LD SP, 0xDFF0
        0xDB, 0xDD, // IN A, (0xDD)
        0x32, 0x00, 0xC0, // LD (0xC000), A
        0x00, // NOP
        0x76, // HALT
    ]);
    rom[0x0066..0x006D].copy_from_slice(&[
        0x3E, 0xA5, // LD A, 0xA5
        0x32, 0x01, 0xC0, // LD (0xC001), A
        0xED, 0x45, // RETN
    ]);

    let mut m = Machine::new(SystemKind::MasterSystem, rom, RamInit::Zero);
    m.io_mut().sms_reset = true;
    m.io_mut().p2.btn1 = true;

    m.step(); // LD SP, 0xDFF0
    m.step(); // IN A, (0xDD)
    m.io_mut().sms_pause_nmi = true;
    m.step(); // LD (0xC000), A -> then services NMI to 0x0066

    assert_eq!(m.mapper().read(0xC000), 0xEB); // bit 4 (Reset) and bit 2 (P2 Btn1) active low
    assert!(!m.io().sms_pause_nmi);
    assert_eq!(m.cpu().pc, 0x0066);

    for _ in 0..8 {
        if m.cpu().halted {
            break;
        }
        m.step();
    }
    assert!(m.cpu().halted);
    assert_eq!(m.mapper().read(0xC001), 0xA5);
}
