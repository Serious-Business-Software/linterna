use lantern::Lantern;
use playdate::{
    CrankMode, DisplayConfig, Dither, LCD_BUFFER_LEN, LCD_COLUMNS, LCD_ROWS, LCD_ROWSIZE,
    PlaydatePlayer, PlaydateRawInput, PlayerConfig,
};
use pong::Pong;
use serde_json::json;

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
fn pong_runs_with_vertical_crank_and_renders_1bit_lcd() {
    let config = json!({ "p1": "human", "p2": "bot" });
    let cfg = PlayerConfig {
        display: DisplayConfig::default(),
        crank: CrankMode::Vertical,
        fps: 50,
        seed: 7,
    };

    let mut idle = PlaydatePlayer::<Pong>::from_json(config.clone(), cfg).unwrap();
    let mut cranked = PlaydatePlayer::<Pong>::from_json(config, cfg).unwrap();
    assert!(!cranked.wants_motion());
    assert_eq!(cranked.fps(), 50);

    let idle_input = PlaydateRawInput::default();
    let crank_up = PlaydateRawInput {
        crank_delta_deg: 12.0,
        ..PlaydateRawInput::default()
    };

    // 25 frames at 50 fps (20_000 us/frame) = 500 ms = exactly 30 ticks at 60 Hz.
    for _ in 0..25 {
        idle.step_frame(&idle_input, 20_000).unwrap();
        cranked.step_frame(&crank_up, 20_000).unwrap();
    }

    assert_eq!(idle.tick_index(), 30);
    assert_eq!(cranked.tick_index(), 30);
    assert_ne!(
        idle.state_hash(),
        cranked.state_hash(),
        "driving player 1 paddle via vertical crank must diverge from idle"
    );

    let lcd = cranked.lcd();
    assert_padding_zeroed(lcd);
    let light = count_light_pixels(lcd);
    let total = (LCD_COLUMNS * LCD_ROWS) as usize;
    assert!(
        light > 200 && light < total - 200,
        "Pong LCD should contain distinct white and black pixels (paddles/ball/court), got {light}/{total} light"
    );
}

#[test]
fn lantern_is_bit_identical_across_runs_for_all_dither_modes() {
    let config_str = r#"{"bot": true}"#;
    let modes = [Dither::Bayer4x4, Dither::Atkinson, Dither::Threshold(96)];

    for dither in modes {
        let cfg = PlayerConfig {
            display: DisplayConfig {
                dither,
                contrast: 10,
                invert: false,
            },
            crank: CrankMode::Off,
            fps: 50,
            seed: 42,
        };

        let mut run_a = PlaydatePlayer::<Lantern>::from_json_str(config_str, cfg).unwrap();
        let mut run_b = PlaydatePlayer::<Lantern>::from_json_str(config_str, cfg).unwrap();
        let raw = PlaydateRawInput::default();

        for _ in 0..15 {
            let lcd_a = *run_a.step_frame(&raw, 20_000).unwrap();
            let lcd_b = *run_b.step_frame(&raw, 20_000).unwrap();
            assert_eq!(lcd_a, lcd_b, "LCD mismatch for dither {dither:?}");
            assert_padding_zeroed(&lcd_a);
        }

        assert_eq!(run_a.tick_index(), 18);
        assert_eq!(run_a.state_hash(), run_b.state_hash());

        let light = count_light_pixels(run_a.lcd());
        let total = (LCD_COLUMNS * LCD_ROWS) as usize;
        assert!(
            light > 0 && light < total,
            "Lantern LCD under {dither:?} should have both lit maze and dark void, got {light}/{total}"
        );
    }
}

#[test]
fn accumulator_clamps_large_dt_and_validates_config() {
    assert!(PlaydatePlayer::<Pong>::from_json_str("{not json", PlayerConfig::default()).is_err());

    let zero_fps = PlayerConfig {
        fps: 0,
        ..PlayerConfig::default()
    };
    assert!(PlaydatePlayer::<Pong>::from_json(json!({}), zero_fps).is_err());

    let mut player = PlaydatePlayer::<Pong>::from_json(json!({}), PlayerConfig::default()).unwrap();
    // 1 second dt_us must clamp to 100_000 us and step at most 5 ticks per frame.
    player
        .step_frame(&PlaydateRawInput::default(), 1_000_000)
        .unwrap();
    assert_eq!(player.tick_index(), 5);

    // Zero dt_us steps zero ticks and returns the valid framebuffer without error.
    let lcd = player.step_frame(&PlaydateRawInput::default(), 0).unwrap();
    assert_padding_zeroed(lcd);
    assert_eq!(player.tick_index(), 5);
}
