//! Runner<G>, Pretend device, 60 Hz NTSC Pace, Joystick/Switches input mapping, and prelude.

use atari2600::pace::Pace;
use atari2600::prelude::*;
use atari2600::pretend::Pretend;
use atari2600::{Controls, StartError, keys};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
struct ToyConfig {
    bad: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
struct ToyState {
    x: i32,
    y: i32,
    fired: u32,
    started: u32,
    selected: u32,
}

struct ToyGame;

impl Game for ToyGame {
    type Config = ToyConfig;
    type State = ToyState;
    const NAME: &'static str = "toy_2600";
    const TICK_RATE: u32 = 30;
    const SCREEN: Screen = Screen {
        size: [160, 192],
        ..Screen::PORTRAIT
    };

    fn init(config: &ToyConfig, _seed: u32) -> Result<ToyState, ConfigError> {
        if config.bad {
            return Err(ConfigError::Invalid {
                field: "bad".into(),
                problem: "refused".into(),
            });
        }
        Ok(ToyState {
            x: 80,
            y: 96,
            fired: 0,
            started: 0,
            selected: 0,
        })
    }

    fn tick(state: &mut ToyState, inputs: &Inputs, ctx: &mut TickCtx) {
        state.x = (state.x + i32::from(inputs.players[0].axis[0]) * 4).clamp(8, 152);
        state.y = (state.y - i32::from(inputs.players[0].axis[1]) * 4).clamp(8, 184);
        if inputs.players[0].buttons & buttons::ACTION != 0 {
            state.fired += 1;
            ctx.emit("fire", 0, 0);
        }
        if inputs.players[0].buttons & buttons::START != 0 {
            state.started += 1;
        }
        if inputs.players[0].buttons & buttons::SECONDARY != 0 {
            state.selected += 1;
        }
    }

    fn hash(state: &ToyState, h: &mut StateHasher) {
        for v in [state.x, state.y] {
            h.write_i32(v);
        }
        for v in [state.fired, state.started, state.selected] {
            h.write_u32(v);
        }
    }

    fn draw(state: &ToyState, out: &mut DrawList) {
        out.push_in(
            Space::Screen,
            1,
            true,
            DrawItem::Rect {
                center: WorldPos::from_units(Fx::from_int(state.x), Fx::from_int(state.y)),
                half: Vec2Fx::new(Fx::from_int(4), Fx::from_int(4)),
                color: Color::Cyan,
            },
        );
    }
}

struct BadRateGame;

impl Game for BadRateGame {
    type Config = ToyConfig;
    type State = ToyState;
    const NAME: &'static str = "bad_rate";
    const TICK_RATE: u32 = 50;

    fn init(config: &ToyConfig, seed: u32) -> Result<ToyState, ConfigError> {
        ToyGame::init(config, seed)
    }

    fn tick(state: &mut ToyState, inputs: &Inputs, ctx: &mut TickCtx) {
        ToyGame::tick(state, inputs, ctx);
    }

    fn hash(state: &ToyState, h: &mut StateHasher) {
        ToyGame::hash(state, h);
    }
}

#[test]
fn pace_supports_ntsc_60hz_divisors_and_rejects_pal_50hz() {
    for valid in [60, 30, 20, 15, 12, 10] {
        let mut pace = Pace::new(valid).unwrap();
        assert_eq!(pace.refresh_rate(), 60);
        // First refresh runs 1 tick.
        assert_eq!(pace.ticks(0), 1);
    }
    assert!(Pace::new(0).is_none());
    assert!(Pace::new(50).is_none());
    assert!(Pace::new(45).is_none());

    // At 30 Hz tick rate on a 60 Hz NTSC TV, 2 NTSC frames (~16_667 us each) advance 1 game tick.
    let mut pace30 = Pace::new(30).unwrap();
    assert_eq!(pace30.ticks(0), 1);
    assert_eq!(pace30.ticks(16_667), 0);
    assert_eq!(pace30.ticks(33_334), 1);
}

#[test]
fn runner_rejects_bad_config_and_unsupported_tick_rate() {
    assert_eq!(
        Runner::<BadRateGame>::new(ToyConfig::default(), 1).unwrap_err(),
        StartError::TickRate(50)
    );
    assert!(matches!(
        Runner::<ToyGame>::new(ToyConfig { bad: true }, 1).unwrap_err(),
        StartError::Config(_)
    ));
}

#[test]
fn runner_drives_joystick_fire_reset_select_and_updates_tia_frame_and_audio() {
    let mut runner = Runner::<ToyGame>::new(ToyConfig::default(), 7).unwrap();
    let mut device = Pretend::new();

    // First NTSC refresh at t=0 runs tick 1.
    device.controls = Controls {
        held: keys::RIGHT | keys::UP | keys::FIRE,
        pressed: keys::RESET | keys::SELECT,
    };
    assert!(runner.frame(&mut device));
    assert_eq!(runner.tick_index(), 1);
    assert_eq!(runner.state().x, 84);
    assert_eq!(runner.state().y, 92);
    assert_eq!(runner.state().fired, 1);
    assert_eq!(runner.state().started, 1);
    assert_eq!(runner.state().selected, 1);
    assert_eq!(device.frames, 1);

    // TIA Player 0 moved right to X = 84 - 4 = 80 and audio channel 0 is sounding!
    assert_eq!(device.last_frame.player0.x, 80);
    assert!(device.last_frame.audio[0].audv > 0);

    // At 30 Hz game tick rate, the next 60 Hz TV frame (16_667 us) runs 0 game ticks,
    // still steps TIA audio decay, and the third TV frame (33_334 us) runs tick 2.
    let v0 = device.last_frame.audio[0].audv;
    device.clock = 16_667;
    device.controls.held = keys::LEFT;
    runner.frame(&mut device);
    assert_eq!(runner.tick_index(), 1);
    assert!(device.last_frame.audio[0].audv < v0);

    device.clock = 33_334;
    runner.frame(&mut device);
    assert_eq!(runner.tick_index(), 2);
    assert_eq!(runner.state().x, 80);

    // Direct fixed-step entry point (`step_ntsc`) advances one NTSC frame without a clock.
    let mut packed = [0_u8; atari2600::tia::PACKED_FRAME_BYTES];
    runner.step_ntsc(keys::RIGHT | keys::FIRE);
    runner.tia_frame().pack(&mut packed);
    let unpacked = atari2600::tia::TiaFrame::unpack(&packed);
    assert_eq!(&unpacked, runner.tia_frame());
}

#[test]
fn atari2600_pad_roundtrips_two_joysticks_and_console_difficulty_switches() {
    let p1 = Atari2600Pad {
        up: true,
        down: false,
        left: false,
        right: true,
        fire: true,
        game_select: true,
        game_reset: false,
        left_difficulty_a: true,
        right_difficulty_a: false,
    };
    let p2 = Atari2600Pad {
        up: false,
        down: true,
        left: true,
        right: false,
        fire: false,
        game_select: true,
        game_reset: true,
        left_difficulty_a: true,
        right_difficulty_a: true,
    };

    let mut inputs = Inputs::default();
    p1.write_into(0, &mut inputs);
    p2.write_into(1, &mut inputs);

    assert_eq!(Atari2600Pad::of(&inputs, 0), p1);
    assert_eq!(Atari2600Pad::of(&inputs, 1), p2);
    assert_eq!(Atari2600Pad::of(&inputs, 9), Atari2600Pad::default());

    // Hardware Pad also decodes Player 2 joystick + difficulty switches into Inputs.
    let mut hw = atari2600::pad::Pad::default();
    hw.read_bits(
        keys::LEFT
            | keys::FIRE
            | keys::LEFT_DIFF_A
            | keys::P2_DOWN
            | keys::P2_RIGHT
            | keys::P2_FIRE,
    );
    let decoded = hw.take();
    let d1 = Atari2600Pad::of(&decoded, 0);
    let d2 = Atari2600Pad::of(&decoded, 1);
    assert!(d1.left && d1.fire && d1.left_difficulty_a && !d1.right_difficulty_a);
    assert!(d2.down && d2.right && d2.fire && d2.left_difficulty_a);
}
