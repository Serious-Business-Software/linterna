use sega8_hw::io::{Controller, IoPorts};
use sega8_hw::psg::Psg;

#[test]
fn sn76489_tone_noise_and_gamegear_stereo_panning() {
    let mut psg = Psg::new();
    // Silence by default (attenuation = 15 on all 4 channels)
    assert_eq!(psg.sample_stereo(), (0, 0));

    // Latch Tone 0 frequency: low 4 bits = 0x0A, then data byte high 6 bits = 0x01 -> period 0x01A (26)
    psg.write(0x8A);
    psg.write(0x01);
    assert_eq!(psg.tone_period(0), 0x01A);

    // Latch Tone 0 volume = 0 (loudest)
    psg.write(0x90);
    assert_eq!(psg.volume(0), 0);

    // Pan Tone 0 to Left channel only: port 0x06 bit 4 = 1 (Left), bit 0 = 0 (Right)
    psg.write_stereo(0x10);
    psg.tick(16 * 30);
    let (left, right) = psg.sample_stereo();
    assert_ne!(left, 0);
    assert_eq!(right, 0);

    // Pan Tone 0 to Right channel only: bit 0 = 1, bit 4 = 0
    psg.write_stereo(0x01);
    let (left2, right2) = psg.sample_stereo();
    assert_eq!(left2, 0);
    assert_ne!(right2, 0);

    // Noise control: white noise (bit 2 = 1), rate 1
    psg.write(0xE5);
    assert_eq!(psg.noise_ctrl(), 0x05);
}

#[test]
fn joypad_ports_dc_dd_and_gamegear_start_port_00() {
    let mut io = IoPorts::new();
    // All buttons released -> active low (all 1s)
    assert_eq!(io.read_dc(), 0xFF);
    assert_eq!(io.read_dd(), 0xFF);
    assert_eq!(io.read_gg_start() & 0x80, 0x80);

    // Press P1 Up, Right, Button 1, Button 2, and GG Start
    io.p1 = Controller {
        up: true,
        right: true,
        btn1: true,
        btn2: true,
        start: true,
        ..Controller::default()
    };
    assert_eq!(io.read_dc() & 0x3F, 0b00_0110); // bits 0,3,4,5 cleared (active low)
    assert_eq!(io.read_gg_start() & 0x80, 0x00);

    // Press P2 Up (port 0xDC bit 6) and P2 Button 1 (port 0xDD bit 2) for Master System
    io.p2.up = true;
    io.p2.btn1 = true;
    assert_eq!(io.read_dc() & 0x40, 0x00);
    assert_eq!(io.read_dd() & 0x04, 0x00);
}
