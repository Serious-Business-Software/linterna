//! STIC projection (BACKTAB, GRAM, 8 MOBs, Color Stack), PSG sound synthesis, and 160x96 RGBA rendering.

use intellivision::palette::{PALETTE_RGBA, SticColor, quantize_color};
use intellivision::prelude::*;
use intellivision::pretend::Pretend;
use intellivision::projector::Projector;
use intellivision::psg::SoundSynth;
use intellivision::render::render_rgba;
use intellivision::stic::{
    BACKTAB_CARDS, HardwareFrameWords, MOB_X_OFFSET, MOB_Y_OFFSET, Mob, SCREEN_HEIGHT,
    SCREEN_WIDTH, SticFrame, SticMode,
};
use serde::{Deserialize, Serialize};

#[test]
fn sixteen_color_palette_quantizes_linterna_colors_accurately() {
    assert_eq!(quantize_color(Color::Clear), None);
    assert_eq!(quantize_color(Color::Black), Some(SticColor::Black as u8));
    assert_eq!(quantize_color(Color::Blue), Some(SticColor::Blue as u8));
    assert_eq!(quantize_color(Color::Red), Some(SticColor::Red as u8));
    assert_eq!(quantize_color(Color::Green), Some(SticColor::Green as u8));
    assert_eq!(quantize_color(Color::Yellow), Some(SticColor::Yellow as u8));
    assert_eq!(quantize_color(Color::White), Some(SticColor::White as u8));
    assert_eq!(quantize_color(Color::Gray), Some(SticColor::Grey as u8));
    assert_eq!(quantize_color(Color::Cyan), Some(SticColor::Cyan as u8));
    assert_eq!(quantize_color(Color::Orange), Some(SticColor::Orange as u8));
    assert_eq!(quantize_color(Color::Pink), Some(SticColor::Pink as u8));
    assert_eq!(quantize_color(Color::Purple), Some(SticColor::Purple as u8));
    assert_eq!(
        quantize_color(Color::Rgba(Rgba::new(255, 255, 255, 0))),
        None
    );
}

#[test]
fn mob_registers_encode_authentic_stic_bitfields_and_coordinate_offsets() {
    let mob = Mob {
        visible: true,
        interact: true,
        double_width: true,
        screen_x: 40,
        screen_y: 24,
        double_y_res: false,
        y_mag: 1,
        flip_x: true,
        flip_y: false,
        behind_background: true,
        gram: true,
        card: 5,
        color: SticColor::Cyan as u8,
    };
    let (rx, ry, ra) = mob.to_registers();
    assert_eq!(rx & 0xFF, (40 + MOB_X_OFFSET) as u16);
    assert_ne!(rx & 0x0200, 0, "VISB bit 9");
    assert_ne!(rx & 0x0100, 0, "INTR bit 8");
    assert_ne!(rx & 0x0400, 0, "XSIZE bit 10");
    assert_eq!(ry & 0x7F, (24 + MOB_Y_OFFSET) as u16);
    assert_ne!(ry & 0x0100, 0, "YSIZE2 normal 8px height bit 8");
    assert_ne!(ry & 0x0400, 0, "XFLIP bit 10");
    assert_ne!(ra & 0x0800, 0, "GRAM bit 11");
    assert_ne!(ra & 0x1000, 0, "Pastel color bit 12 for Cyan (9)");
    assert_ne!(ra & 0x2000, 0, "PRIO behind background bit 13");
    assert_eq!(Mob::from_registers(rx, ry, ra), mob);
}

#[test]
fn projector_encodes_grom_text_without_gram_and_allocates_hardware_mobs_and_gram_tiles() {
    let mut list = DrawList::default();
    // Background horizontal stripe across top 8 rows to exercise BACKTAB/GRAM/Color Stack.
    list.push_in(
        Space::Screen,
        1,
        false,
        DrawItem::Fill {
            center: WorldPos::from_units(Fx::from_int(80), Fx::from_int(4)),
            half: Vec2Fx::new(Fx::from_int(80), Fx::from_int(4)),
            shape: FillShape::Rect,
            color: Color::Blue.rgba(),
            layer: -2,
        },
    );
    // Crisp HUD text using built-in GROM ASCII cards (consumes 0 GRAM!).
    list.push_in(
        Space::Screen,
        2,
        false,
        DrawItem::Text {
            pos: WorldPos::from_units(Fx::from_int(0), Fx::from_int(0)),
            text: "SC 120".into(),
            font: FontId::DEFAULT,
            px: 8,
            color: Color::Yellow,
            align: Align::Left,
            max_width: None,
            layer: 2,
        },
    );
    // Small moving actor -> hardware MOB!
    list.push_in(
        Space::Screen,
        3,
        false,
        DrawItem::Circle {
            center: WorldPos::from_units(Fx::from_int(60), Fx::from_int(48)),
            radius: Fx::from_int(3),
            color: Color::Cyan,
        },
    );
    // Background geometry -> custom GRAM card in BACKTAB!
    list.push_in(
        Space::Screen,
        4,
        false,
        DrawItem::Rect {
            center: WorldPos::from_units(Fx::from_int(20), Fx::from_int(74)),
            half: Vec2Fx::new(Fx::from_int(12), Fx::from_int(3)),
            color: Color::Green,
        },
    );

    let mut projector = Projector::new();
    let view = View {
        center: WorldPos::default(),
        half_height: Fx::from_int(48),
    };
    let frame = projector.project(&list, [160, 96], view, Some(Color::Black));

    // Verify "SC 120" sits in BACKTAB cells 0..6 using GROM (bit 11 == 0) and Yellow (6).
    for (col, ch) in "SC 120".bytes().enumerate() {
        let word = frame.backtab[col];
        assert_eq!(word & 0x0800, 0, "HUD text must use GROM, not GRAM");
        let grom_card = ((word >> 3) & 0xFF) as u8;
        assert_eq!(grom_card, ch - b' ');
        let fg = ((word & 0x0007) | ((word >> 9) & 0x0008)) as u8;
        assert_eq!(fg, SticColor::Yellow as u8);
    }

    // Verify hardware MOB 0 was allocated for the moving circle at screen (57, 45) -> (+8, +8) STIC coords.
    assert!(frame.mobs[0].visible);
    assert_eq!(frame.mobs[0].color, SticColor::Cyan as u8);

    // Render 160x96 RGBA and verify exact dimensions and rendered Cyan MOB pixel at (60, 48).
    let rgba = render_rgba(&frame);
    assert_eq!(rgba.len(), SCREEN_WIDTH * SCREEN_HEIGHT * 4);
    let idx = (48 * SCREEN_WIDTH + 60) * 4;
    assert_eq!(&rgba[idx..idx + 4], &PALETTE_RGBA[SticColor::Cyan as usize]);
}

#[test]
fn hardware_frame_words_round_trip_stic_backtab_gram_and_psg() {
    let mut frame = SticFrame::new(SticMode::ColorStack);
    frame.border = SticColor::Blue as u8;
    frame.color_stack = [0, 1, 4, 8];
    frame.backtab[0] = 0x1086;
    frame.backtab[BACKTAB_CARDS - 1] = 0x0815;
    frame.gram[0] = [0xAA, 0x55, 0xAA, 0x55, 0xAA, 0x55, 0xAA, 0x55];
    frame.gram_used = 1;
    frame.mobs[0] = Mob {
        visible: true,
        interact: false,
        double_width: false,
        screen_x: 32,
        screen_y: 40,
        double_y_res: false,
        y_mag: 1,
        flip_x: false,
        flip_y: false,
        behind_background: false,
        gram: true,
        card: 0,
        color: SticColor::Red as u8,
    };
    frame.psg.set_tone(0, 0x01A4, 12);

    let mut words = HardwareFrameWords::default();
    frame.write_hardware_words(&mut words);
    let restored = SticFrame::from_hardware_words(&words);
    assert_eq!(restored.border, frame.border);
    assert_eq!(restored.color_stack, frame.color_stack);
    assert_eq!(restored.backtab[0], frame.backtab[0]);
    assert_eq!(
        restored.backtab[BACKTAB_CARDS - 1],
        frame.backtab[BACKTAB_CARDS - 1]
    );
    assert_eq!(restored.gram[0], frame.gram[0]);
    assert_eq!(restored.mobs[0], frame.mobs[0]);
    assert_eq!(restored.psg.channel_period(0), 0x01A4);
    assert_eq!(restored.psg.channel_volume(0), 12);
    assert!(restored.psg.tone_enabled(0));
}

#[test]
fn psg_synth_drives_three_channels_and_decays_to_silence() {
    let mut synth = SoundSynth::new();
    synth.trigger(Event {
        kind: "pickup",
        id: 0,
        value: 10,
    });
    let active = synth.step_frame();
    assert!(active.channel_volume(0) > 0);
    assert!(active.tone_enabled(0));
    assert!(active.channel_period(0) > 0);

    let mut final_state = active;
    for _ in 0..40 {
        final_state = synth.step_frame();
    }
    assert_eq!(final_state.channel_volume(0), 0);
    assert_eq!(final_state.channel_volume(1), 0);
    assert_eq!(final_state.channel_volume(2), 0);
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
struct MiniConfig;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct MiniState {
    x: i32,
    score: u32,
}

struct MiniGame;

impl Game for MiniGame {
    type Config = MiniConfig;
    type State = MiniState;
    const NAME: &'static str = "mini_intv";
    const TICK_RATE: u32 = 30;
    const SCREEN: Screen = Screen {
        size: [160, 96],
        ..Screen::LANDSCAPE
    };

    fn init(_: &MiniConfig, _: u32) -> Result<MiniState, ConfigError> {
        Ok(MiniState { x: 40, score: 0 })
    }

    fn tick(state: &mut MiniState, inputs: &Inputs, ctx: &mut TickCtx) {
        state.x = (state.x + i32::from(inputs.players[0].axis[0]) * 4).clamp(8, 152);
        if inputs.players[0].buttons & buttons::ACTION != 0 {
            state.score += 1;
            ctx.emit("pickup", state.score, 0);
        }
    }

    fn hash(state: &MiniState, h: &mut StateHasher) {
        h.write_i32(state.x);
        h.write_u32(state.score);
    }

    fn draw(state: &MiniState, out: &mut DrawList) {
        out.push_in(
            Space::Screen,
            1,
            false,
            DrawItem::Number {
                pos: WorldPos::from_units(Fx::from_int(20), Fx::from_int(4)),
                value: state.score,
                digit_height: Fx::from_int(8),
                color: Color::White,
            },
        );
        out.push_in(
            Space::Screen,
            2,
            false,
            DrawItem::Circle {
                center: WorldPos::from_units(Fx::from_int(state.x), Fx::from_int(50)),
                radius: Fx::from_int(3),
                color: Color::Yellow,
            },
        );
    }
}

#[test]
fn runner_steps_game_on_pretend_device_and_updates_mobs_and_psg() {
    let mut runner = Runner::<MiniGame>::new(MiniConfig, 7).unwrap();
    let mut device = Pretend::default();
    device.controllers[0].disc = Some(DiscDir::E);
    device.controllers[0].actions = ActionButtons::TOP;

    device.clock = 0;
    assert!(runner.frame(&mut device));
    assert_eq!(runner.state().x, 44);
    assert_eq!(runner.state().score, 1);
    assert!(device.last_frame.mobs[0].visible);
    assert!(device.last_frame.psg.channel_volume(0) > 0);
}
