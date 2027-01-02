//! NTSC 128-color TIA palette quantization, authentic PF0/PF1/PF2 hardware bit ordering,
//! packed 1 KB TiaFrame serialization, and TIA scanline priority rendering.

use atari2600::palette::{NTSC_PALETTE, color_to_tia, rgb_to_tia, tia_to_rgb};
use atari2600::tia::{
    CTRLPF_PFP, CTRLPF_REF, CTRLPF_SCORE, HEIGHT, PACKED_FRAME_BYTES, PF_COLS, PF_ROWS, TiaFrame,
    WIDTH, render_rgba,
};
use game::{Color, Rgba};

#[test]
fn ntsc_palette_has_128_distinct_entries_and_quantizes_named_colors() {
    assert_eq!(NTSC_PALETTE.len(), 128);
    assert_eq!(tia_to_rgb(0x00), [0, 0, 0]);
    // Odd bit 0 is ignored by TIA hardware: 0x0E and 0x0F are the same bright white.
    assert_eq!(tia_to_rgb(0x0E), tia_to_rgb(0x0F));
    assert!(tia_to_rgb(0x0E)[0] >= 220);

    assert_eq!(rgb_to_tia(0, 0, 0), 0x00);
    assert_eq!(rgb_to_tia(255, 255, 255), 0x0E);
    assert_eq!(color_to_tia(Color::Clear), None);
    assert_eq!(color_to_tia(Color::Rgba(Rgba::new(200, 50, 50, 0))), None);
    assert_eq!(color_to_tia(Color::Black), Some(0x00));
    assert_eq!(color_to_tia(Color::White), Some(0x0E));

    let red = color_to_tia(Color::Red).unwrap();
    let green = color_to_tia(Color::Green).unwrap();
    let blue = color_to_tia(Color::Blue).unwrap();
    let yellow = color_to_tia(Color::Yellow).unwrap();
    assert_eq!(red & 1, 0);
    assert_ne!(red >> 4, green >> 4);
    assert_ne!(green >> 4, blue >> 4);
    assert_ne!(yellow >> 4, blue >> 4);
}

#[test]
fn playfield_registers_use_authentic_tia_bit_orders_across_all_40_columns() {
    assert_eq!(PF_COLS, 40);
    assert_eq!(PF_ROWS, 48);

    // PF0 upper nibble is LSB-first (col 0 -> bit 4, col 3 -> bit 7); lower nibble is unused 0.
    for (col, expected_mask) in [(0, 0x10_u8), (1, 0x20), (2, 0x40), (3, 0x80)] {
        let mut frame = TiaFrame::new();
        frame.set_pf(col, 5, true);
        assert_eq!(frame.pf_left(5)[0], expected_mask, "left PF0 col {col}");
        assert!(frame.pf(col, 5));
        assert!(!frame.pf(col + 1, 5));
    }

    // PF1 is MSB-first (col 4 -> bit 7, col 11 -> bit 0).
    for (col, expected_mask) in [
        (4, 0x80_u8),
        (5, 0x40),
        (6, 0x20),
        (7, 0x10),
        (8, 0x08),
        (9, 0x04),
        (10, 0x02),
        (11, 0x01),
    ] {
        let mut frame = TiaFrame::new();
        frame.set_pf(col, 7, true);
        assert_eq!(frame.pf_left(7)[1], expected_mask, "left PF1 col {col}");
        assert!(frame.pf(col, 7));
    }

    // PF2 is LSB-first (col 12 -> bit 0, col 19 -> bit 7).
    for (col, expected_mask) in [
        (12, 0x01_u8),
        (13, 0x02),
        (14, 0x04),
        (15, 0x08),
        (16, 0x10),
        (17, 0x20),
        (18, 0x40),
        (19, 0x80),
    ] {
        let mut frame = TiaFrame::new();
        frame.set_pf(col, 9, true);
        assert_eq!(frame.pf_left(9)[2], expected_mask, "left PF2 col {col}");
        assert!(frame.pf(col, 9));
    }

    // Right half (asymmetric non-reflected: cols 20..40) repeats PF0, PF1, PF2 identically.
    let mut frame = TiaFrame::new();
    frame.set_pf(20, 12, true);
    frame.set_pf(24, 12, true);
    frame.set_pf(39, 12, true);
    assert_eq!(frame.pf_right(12), [0x10, 0x80, 0x80]);
    assert!(frame.pf(20, 12));
    assert!(frame.pf(24, 12));
    assert!(frame.pf(39, 12));
    assert!(!frame.pf(0, 12));
}

#[test]
fn packed_tia_frame_roundtrips_every_register_and_scanline_table() {
    let mut frame = TiaFrame::new();
    frame.colubk = 0x02;
    frame.colupf = 0x1E;
    frame.colup0 = 0x44;
    frame.colup1 = 0x86;
    frame.ctrlpf = 0x20;
    frame.player0.x = 37;
    frame.player0.nusiz = 0x05;
    frame.player0.reflect = true;
    frame.player0.lines[40] = 0b1011_0001;
    frame.player1.x = 122;
    frame.player1.nusiz = 0x07;
    frame.player1.lines[99] = 0b1111_0000;
    frame.missile0.x = 55;
    frame.missile0.width_shift = 1;
    frame.missile0.enable_span(10, 22);
    frame.missile1.x = 140;
    frame.missile1.width_shift = 2;
    frame.missile1.enable_span(31, 45);
    frame.ball.x = 80;
    frame.ball.width_shift = 2;
    frame.ball.enable_span(60, 76);
    frame.set_pf(0, 0, true);
    frame.set_pf(11, 23, true);
    frame.set_pf(39, 47, true);
    frame.audio[0].audc = 4;
    frame.audio[0].audf = 12;
    frame.audio[0].audv = 11;
    frame.audio[1].audc = 8;
    frame.audio[1].audf = 19;
    frame.audio[1].audv = 7;

    let mut buf = [0_u8; PACKED_FRAME_BYTES];
    frame.pack(&mut buf);
    let unpacked = TiaFrame::unpack(&buf);
    assert_eq!(unpacked, frame);
}

#[test]
fn render_rgba_implements_tia_priority_stretch_reflection_and_ctrlpf_modes() {
    let mut frame = TiaFrame::new();
    frame.colubk = 0x00;
    frame.colupf = 0x1C;
    frame.colup0 = 0x44;
    frame.colup1 = 0x88;

    // Put playfield, ball, player 1, and player 0 all overlapping at (40, 20).
    // Playfield col 10 covers X 40..44; row 5 covers Y 20..24.
    frame.set_pf(10, 5, true);
    frame.ball.x = 40;
    frame.ball.width_shift = 1;
    frame.ball.enable_span(20, 24);
    frame.player1.x = 40;
    frame.player1.lines[20] = 0xFF;
    frame.player0.x = 40;
    frame.player0.lines[20] = 0b1000_0000;

    let rgba = render_rgba(&frame);
    assert_eq!(rgba.len(), WIDTH * HEIGHT * 4);
    let px = |buf: &[u8], x: usize, y: usize| -> [u8; 4] {
        let at = (y * WIDTH + x) * 4;
        [buf[at], buf[at + 1], buf[at + 2], buf[at + 3]]
    };
    let want = |tia: u8| -> [u8; 4] {
        let [r, g, b] = tia_to_rgb(tia);
        [r, g, b, 255]
    };

    // Standard priority: P0 > P1 > PF/BL > BK.
    assert_eq!(px(&rgba, 40, 20), want(0x44), "P0 beats P1 and PF");
    assert_eq!(
        px(&rgba, 41, 20),
        want(0x88),
        "P1 beats PF where P0 bit is 0"
    );
    assert_eq!(
        px(&rgba, 42, 21),
        want(0x1C),
        "PF shows on line 21 where P0/P1 are 0"
    );
    assert_eq!(
        px(&rgba, 0, 0),
        want(0x00),
        "background outside all objects"
    );

    // Playfield priority (CTRLPF_PFP): PF/BL beats P0 and P1.
    frame.ctrlpf = CTRLPF_PFP;
    let pfp_rgba = render_rgba(&frame);
    assert_eq!(
        px(&pfp_rgba, 40, 20),
        want(0x1C),
        "PF beats P0 when PFP is set"
    );

    // Score mode (CTRLPF_SCORE): left playfield uses COLUP0, right playfield uses COLUP1.
    frame.ctrlpf = CTRLPF_SCORE;
    frame.player0.lines[20] = 0;
    frame.player1.lines[20] = 0;
    frame.ball.clear();
    frame.set_pf(30, 5, true); // col 30 -> X 120..124 (right half)
    let score_rgba = render_rgba(&frame);
    assert_eq!(
        px(&score_rgba, 40, 20),
        want(0x44),
        "left PF in score mode uses COLUP0"
    );
    assert_eq!(
        px(&score_rgba, 120, 20),
        want(0x88),
        "right PF in score mode uses COLUP1"
    );

    // Reflected playfield (CTRLPF_REF) + double-width reflected Player 0.
    let mut ref_frame = TiaFrame::new();
    ref_frame.colubk = 0x00;
    ref_frame.colupf = 0xAE;
    ref_frame.colup0 = 0x3A;
    ref_frame.ctrlpf = CTRLPF_REF;
    ref_frame.set_pf(0, 0, true); // Leftmost col 0 mirrors to rightmost col 39 (X 156..160)
    ref_frame.player0.x = 50;
    ref_frame.player0.nusiz = 0x05; // 2x width (16 px)
    ref_frame.player0.reflect = true;
    ref_frame.player0.lines[10] = 0b1000_0000; // MSB reflected -> rightmost 2 pixels (X 64, 65)
    let ref_rgba = render_rgba(&ref_frame);
    assert_eq!(px(&ref_rgba, 0, 0), want(0xAE));
    assert_eq!(px(&ref_rgba, 159, 0), want(0xAE));
    assert_eq!(px(&ref_rgba, 50, 10), want(0x00));
    assert_eq!(px(&ref_rgba, 64, 10), want(0x3A));
    assert_eq!(px(&ref_rgba, 65, 10), want(0x3A));
}
