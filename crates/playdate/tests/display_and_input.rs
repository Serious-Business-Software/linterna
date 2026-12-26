use game::input::buttons;
use playdate::{
    BTN_A, BTN_B, BTN_DOWN, BTN_LEFT, BTN_RIGHT, BTN_UP, CrankMode, DisplayConfig, Dither,
    LCD_BUFFER_LEN, LCD_COLUMNS, LCD_ROWS, LCD_ROWSIZE, PlaydateRawInput, lcd_to_rgba,
    lcd_to_rgba_bw, map_inputs, quantize_rgba_to_lcd,
};
use render_core::image::RgbaImage;

fn solid_image(r: u8, g: u8, b: u8) -> RgbaImage {
    let mut pixels = Vec::with_capacity(LCD_COLUMNS as usize * LCD_ROWS as usize * 4);
    for _ in 0..(LCD_COLUMNS * LCD_ROWS) {
        pixels.extend_from_slice(&[r, g, b, 255]);
    }
    RgbaImage {
        width: LCD_COLUMNS,
        height: LCD_ROWS,
        pixels,
    }
}

fn count_light_pixels(lcd: &[u8; LCD_BUFFER_LEN]) -> usize {
    let mut light = 0usize;
    for y in 0..LCD_ROWS as usize {
        for byte in &lcd[y * LCD_ROWSIZE..y * LCD_ROWSIZE + 50] {
            light += byte.count_ones() as usize;
        }
    }
    light
}

fn assert_padding_zeroed(lcd: &[u8; LCD_BUFFER_LEN]) {
    for y in 0..LCD_ROWS as usize {
        assert_eq!(lcd[y * LCD_ROWSIZE + 50], 0, "row {y} byte 50 must be zero");
        assert_eq!(lcd[y * LCD_ROWSIZE + 51], 0, "row {y} byte 51 must be zero");
    }
}

#[test]
fn lcd_constants_and_padding_bytes_are_strictly_zeroed() {
    assert_eq!(LCD_COLUMNS, 400);
    assert_eq!(LCD_ROWS, 240);
    assert_eq!(LCD_ROWSIZE, 52);
    assert_eq!(LCD_BUFFER_LEN, 12_480);

    let white = solid_image(255, 255, 255);
    let mut buf = [0xFFu8; LCD_BUFFER_LEN];
    quantize_rgba_to_lcd(&white, DisplayConfig::default(), &mut buf).unwrap();

    for y in 0..LCD_ROWS as usize {
        for x_byte in 0..50 {
            assert_eq!(buf[y * LCD_ROWSIZE + x_byte], 0xFF);
        }
    }
    assert_padding_zeroed(&buf);
}

#[test]
fn msb_bit_ordering_across_byte_and_row_boundaries() {
    let mut img = solid_image(0, 0, 0);
    let lit_coords = [(0u32, 0u32), (7, 0), (8, 0), (399, 0), (1, 1), (399, 239)];
    for &(x, y) in &lit_coords {
        let i = ((y * LCD_COLUMNS + x) * 4) as usize;
        img.pixels[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
    }

    let mut buf = [0u8; LCD_BUFFER_LEN];
    let cfg = DisplayConfig {
        dither: Dither::Threshold(128),
        contrast: 0,
        invert: false,
    };
    quantize_rgba_to_lcd(&img, cfg, &mut buf).unwrap();

    assert_eq!(buf[0], 0x80 | 0x01); // x=0 (MSB) and x=7 (LSB)
    assert_eq!(buf[1], 0x80); // x=8 (MSB of byte 1)
    assert_eq!(buf[49], 0x01); // x=399 (LSB of byte 49)
    assert_eq!(buf[LCD_ROWSIZE], 0x40); // (1, 1) -> bit 6
    assert_eq!(buf[239 * LCD_ROWSIZE + 49], 0x01); // (399, 239)
    assert_eq!(count_light_pixels(&buf), lit_coords.len());
    assert_padding_zeroed(&buf);
}

#[test]
fn all_three_dither_modes_handle_black_white_and_mid_gray() {
    let black = solid_image(0, 0, 0);
    let white = solid_image(255, 255, 255);
    let gray = solid_image(128, 128, 128);
    let total = (LCD_COLUMNS * LCD_ROWS) as usize;

    for dither in [Dither::Bayer4x4, Dither::Atkinson, Dither::Threshold(128)] {
        let cfg = DisplayConfig {
            dither,
            contrast: 0,
            invert: false,
        };
        let mut out = [0xAAu8; LCD_BUFFER_LEN];

        quantize_rgba_to_lcd(&black, cfg, &mut out).unwrap();
        assert_eq!(count_light_pixels(&out), 0, "black failed for {dither:?}");
        assert_padding_zeroed(&out);

        quantize_rgba_to_lcd(&white, cfg, &mut out).unwrap();
        assert_eq!(
            count_light_pixels(&out),
            total,
            "white failed for {dither:?}"
        );
        assert_padding_zeroed(&out);

        quantize_rgba_to_lcd(&gray, cfg, &mut out).unwrap();
        let lit = count_light_pixels(&out);
        assert_padding_zeroed(&out);
        match dither {
            Dither::Bayer4x4 => assert_eq!(lit, total / 2),
            Dither::Atkinson => {
                let ratio = lit as f64 / total as f64;
                assert!(
                    (0.45..=0.55).contains(&ratio),
                    "Atkinson 50% gray ratio out of range: {ratio}"
                );
            }
            Dither::Threshold(128) => assert_eq!(lit, total),
            Dither::Threshold(_) => unreachable!(),
        }
    }

    let mut out = [0u8; LCD_BUFFER_LEN];
    quantize_rgba_to_lcd(
        &gray,
        DisplayConfig {
            dither: Dither::Threshold(129),
            contrast: 0,
            invert: false,
        },
        &mut out,
    )
    .unwrap();
    assert_eq!(count_light_pixels(&out), 0);
}

#[test]
fn contrast_invert_and_preview_palettes() {
    let dark_gray = solid_image(100, 100, 100);
    let bright_gray = solid_image(160, 160, 160);
    let mut low = [0u8; LCD_BUFFER_LEN];
    let mut high = [0u8; LCD_BUFFER_LEN];

    // Positive contrast pushes dark gray darker and bright gray brighter.
    quantize_rgba_to_lcd(
        &dark_gray,
        DisplayConfig {
            dither: Dither::Threshold(80),
            contrast: 0,
            invert: false,
        },
        &mut low,
    )
    .unwrap();
    quantize_rgba_to_lcd(
        &dark_gray,
        DisplayConfig {
            dither: Dither::Threshold(80),
            contrast: 100,
            invert: false,
        },
        &mut high,
    )
    .unwrap();
    assert_eq!(count_light_pixels(&low), (LCD_COLUMNS * LCD_ROWS) as usize);
    assert_eq!(count_light_pixels(&high), 0);

    // Extreme out-of-range contrast clamps safely without panicking or inverting.
    quantize_rgba_to_lcd(
        &bright_gray,
        DisplayConfig {
            dither: Dither::Threshold(180),
            contrast: 500,
            invert: false,
        },
        &mut high,
    )
    .unwrap();
    assert_eq!(count_light_pixels(&high), (LCD_COLUMNS * LCD_ROWS) as usize);

    // Invert flips pure black into pure white and renders expected palettes.
    let black = solid_image(0, 0, 0);
    let mut inv = [0u8; LCD_BUFFER_LEN];
    quantize_rgba_to_lcd(
        &black,
        DisplayConfig {
            dither: Dither::Bayer4x4,
            contrast: 0,
            invert: true,
        },
        &mut inv,
    )
    .unwrap();
    assert_eq!(count_light_pixels(&inv), (LCD_COLUMNS * LCD_ROWS) as usize);

    // Clear one pixel at (0, 0) to verify both light and dark colors in both preview functions.
    inv[0] &= !0x80;
    let warm = lcd_to_rgba(&inv);
    assert_eq!(warm.pixel(0, 0), [0x31, 0x2F, 0x28, 0xFF]);
    assert_eq!(warm.pixel(1, 0), [0xB1, 0xAF, 0xA8, 0xFF]);

    let bw = lcd_to_rgba_bw(&inv);
    assert_eq!(bw.pixel(0, 0), [0x00, 0x00, 0x00, 0xFF]);
    assert_eq!(bw.pixel(1, 0), [0xFF, 0xFF, 0xFF, 0xFF]);
}

#[test]
fn quantize_rejects_invalid_dimensions_and_pixel_length() {
    let mut out = [0u8; LCD_BUFFER_LEN];
    let wrong_dims = RgbaImage {
        width: 320,
        height: 240,
        pixels: vec![0; 320 * 240 * 4],
    };
    assert!(quantize_rgba_to_lcd(&wrong_dims, DisplayConfig::default(), &mut out).is_err());

    let wrong_len = RgbaImage {
        width: LCD_COLUMNS,
        height: LCD_ROWS,
        pixels: vec![0; 16],
    };
    assert!(quantize_rgba_to_lcd(&wrong_len, DisplayConfig::default(), &mut out).is_err());
}

#[test]
fn dpad_and_face_buttons_map_with_linterna_sign_conventions() {
    let right_up = PlaydateRawInput {
        buttons: BTN_RIGHT | BTN_UP | BTN_A,
        ..PlaydateRawInput::default()
    };
    let mapped = map_inputs(&right_up, CrankMode::Off, false);
    assert_eq!(mapped.players[0].axis, [1, 1]);
    assert_eq!(mapped.players[0].buttons, buttons::ACTION);

    let left_down = PlaydateRawInput {
        buttons: BTN_LEFT | BTN_DOWN | BTN_B,
        ..PlaydateRawInput::default()
    };
    let mapped = map_inputs(&left_down, CrankMode::Off, false);
    assert_eq!(mapped.players[0].axis, [-1, -1]);
    assert_eq!(
        mapped.players[0].buttons,
        buttons::BACK | buttons::SECONDARY
    );

    // Opposite directions cancel to zero.
    let opposed = PlaydateRawInput {
        buttons: BTN_LEFT | BTN_RIGHT | BTN_UP | BTN_DOWN,
        ..PlaydateRawInput::default()
    };
    assert_eq!(
        map_inputs(&opposed, CrankMode::Off, false).players[0].axis,
        [0, 0]
    );
}

#[test]
fn crank_modes_deadzone_docked_and_non_finite_handling() {
    // Deadzone boundary: <= 1.5 deg produces no movement; > 1.5 deg does.
    let below = PlaydateRawInput {
        crank_delta_deg: 1.5,
        ..PlaydateRawInput::default()
    };
    assert_eq!(
        map_inputs(&below, CrankMode::Vertical, false).players[0].axis,
        [0, 0]
    );

    let up = PlaydateRawInput {
        crank_delta_deg: 2.0,
        ..PlaydateRawInput::default()
    };
    assert_eq!(
        map_inputs(&up, CrankMode::Vertical, false).players[0].axis,
        [0, 1]
    );
    assert_eq!(
        map_inputs(&up, CrankMode::Horizontal, false).players[0].axis,
        [1, 0]
    );

    let down = PlaydateRawInput {
        crank_delta_deg: -3.0,
        ..PlaydateRawInput::default()
    };
    assert_eq!(
        map_inputs(&down, CrankMode::Vertical, false).players[0].axis,
        [0, -1]
    );
    assert_eq!(
        map_inputs(&down, CrankMode::Horizontal, false).players[0].axis,
        [-1, 0]
    );

    // Aim mode: 0 deg -> [+MAX, 0], 90 deg -> [0, +MAX], 180 deg -> [-MAX, 0].
    let aim0 = PlaydateRawInput {
        crank_deg: 0.0,
        ..PlaydateRawInput::default()
    };
    assert_eq!(
        map_inputs(&aim0, CrankMode::Aim, false).aim[0],
        Some([i16::MAX, 0])
    );
    let aim90 = PlaydateRawInput {
        crank_deg: 90.0,
        ..PlaydateRawInput::default()
    };
    assert_eq!(
        map_inputs(&aim90, CrankMode::Aim, false).aim[0],
        Some([0, i16::MAX])
    );
    let aim180 = PlaydateRawInput {
        crank_deg: 180.0,
        ..PlaydateRawInput::default()
    };
    assert_eq!(
        map_inputs(&aim180, CrankMode::Aim, false).aim[0],
        Some([-i16::MAX, 0])
    );

    // Wheel mode converts crank delta to mouse wheel notches.
    let wheel = PlaydateRawInput {
        crank_delta_deg: -30.0,
        ..PlaydateRawInput::default()
    };
    assert_eq!(
        map_inputs(&wheel, CrankMode::Wheel, false)
            .mouse
            .unwrap()
            .wheel,
        -2
    );

    // Docked crank suppresses all crank modes.
    let docked = PlaydateRawInput {
        crank_deg: 45.0,
        crank_delta_deg: 45.0,
        crank_docked: true,
        ..PlaydateRawInput::default()
    };
    for mode in [
        CrankMode::Vertical,
        CrankMode::Horizontal,
        CrankMode::Aim,
        CrankMode::Wheel,
        CrankMode::Off,
    ] {
        let out = map_inputs(&docked, mode, false);
        assert_eq!(out.players[0].axis, [0, 0]);
        assert_eq!(out.aim[0], None);
        assert_eq!(out.mouse, None);
    }

    // Non-finite floats are ignored safely.
    let nan_input = PlaydateRawInput {
        crank_deg: f32::NAN,
        crank_delta_deg: f32::INFINITY,
        ..PlaydateRawInput::default()
    };
    assert_eq!(
        map_inputs(&nan_input, CrankMode::Vertical, false).players[0].axis,
        [0, 0]
    );
    assert_eq!(map_inputs(&nan_input, CrankMode::Aim, false).aim[0], None);
    assert_eq!(map_inputs(&nan_input, CrankMode::Wheel, false).mouse, None);
}

#[test]
fn accelerometer_maps_to_motion_down_only_when_requested() {
    let raw = PlaydateRawInput {
        accel: Some([0.5, -1.0, 3.0]),
        ..PlaydateRawInput::default()
    };
    assert_eq!(map_inputs(&raw, CrankMode::Off, false).motion, None);

    let mapped = map_inputs(&raw, CrankMode::Off, true);
    let motion = mapped.motion.expect("motion should be populated");
    assert_eq!(motion.down, [32, -64, 127]);
    assert_eq!(motion.turned, [0, 0, 0]);
    assert_eq!(motion.push, 0);

    let nan_accel = PlaydateRawInput {
        accel: Some([0.0, f32::NAN, -1.0]),
        ..PlaydateRawInput::default()
    };
    assert_eq!(map_inputs(&nan_accel, CrankMode::Off, true).motion, None);
}
