//! Portable `gameboy::Runner` stepping, deterministic parity with `Session`,
//! battery-backed SRAM saves, suspend/resume, and direct `vblank_step` ABI output.

use gameboy::ppu::ABI_BYTES;
use gameboy::prelude::*;
use gameboy::pretend::Pretend;
use gameboy::{Buttons, PpuState, Runner, StartError, keys};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
struct TinyConfig {
    step_px: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct TinyState {
    x: i32,
    y: i32,
    coins: u32,
    step_px: i32,
    suspended_count: u32,
}

struct TinyGame;

impl Game for TinyGame {
    type Config = TinyConfig;
    type State = TinyState;
    const NAME: &'static str = "tiny_gb";
    const TICK_RATE: u32 = 60;
    const SCREEN: Screen = Screen::new(160, 144);

    fn init(cfg: &TinyConfig, _seed: u32) -> Result<TinyState, ConfigError> {
        if cfg.step_px <= 0 {
            return Err(ConfigError::Invalid {
                field: "step_px".into(),
                problem: "must be positive".into(),
            });
        }
        Ok(TinyState {
            x: 0,
            y: 0,
            coins: 0,
            step_px: cfg.step_px,
            suspended_count: 0,
        })
    }

    fn tick(state: &mut TinyState, inputs: &Inputs, ctx: &mut TickCtx) {
        let p = inputs.players[0];
        if (p.buttons & buttons::BACKGROUNDED) != 0 {
            state.suspended_count += 1;
            ctx.save_to(0);
            return;
        }
        state.x += i32::from(p.axis[0]) * state.step_px;
        state.y += i32::from(p.axis[1]) * state.step_px;
        if (p.buttons & buttons::ACTION) != 0 {
            state.coins += 1;
            ctx.emit("coin", 0, state.coins as i32);
        }
        if (p.buttons & buttons::START) != 0 {
            ctx.save_to(0);
        }
        if (p.buttons & buttons::BACK) != 0 {
            ctx.load_from(0);
        }
    }

    fn hash(state: &TinyState, h: &mut StateHasher) {
        h.write_i32(state.x);
        h.write_i32(state.y);
        h.write_u32(state.coins);
        h.write_u32(state.suspended_count);
    }

    fn view(_state: &TinyState) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(72),
        }
    }

    fn background(_state: &TinyState) -> Option<Color> {
        Some(Color::Dim)
    }

    fn draw(state: &TinyState, out: &mut DrawList) {
        out.push(
            1,
            false,
            DrawItem::Rect {
                center: WorldPos::from_units(Fx::from_int(state.x), Fx::from_int(state.y)),
                half: Vec2Fx::new(Fx::from_int(4), Fx::from_int(4)),
                color: Color::White,
            },
        );
    }
}

impl SaveGame for TinyGame {
    const SLOTS: &'static [&'static str] = &["slot_a"];
}

struct BadRateGame;

impl Game for BadRateGame {
    type Config = ();
    type State = ();
    const NAME: &'static str = "bad_rate";
    const TICK_RATE: u32 = 47;

    fn init(_: &(), _: u32) -> Result<(), ConfigError> {
        Ok(())
    }

    fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}

    fn hash(_: &(), _: &mut StateHasher) {}

    fn draw(_: &(), _: &mut DrawList) {}
}

#[test]
fn runner_rejects_bad_config_and_incompatible_tick_rate() {
    let bad_cfg = Runner::<TinyGame>::new(TinyConfig { step_px: 0 }, 1);
    assert!(matches!(bad_cfg, Err(StartError::Config(_))));

    let bad_rate = Runner::<BadRateGame>::new((), 1);
    assert_eq!(bad_rate.err(), Some(StartError::TickRate(47)));
}

#[test]
fn runner_matches_session_hashes_and_moves_oam_sprites_and_saves_to_sram() {
    let cfg = TinyConfig { step_px: 4 };
    let mut runner = Runner::<TinyGame>::new(cfg.clone(), 7)
        .unwrap()
        .with_saves();
    let mut session = Session::<TinyGame>::unrecorded(cfg, 7).unwrap();
    // Frame 1: move right + press A (collect coin)
    let mut device = Pretend {
        buttons: Buttons {
            held: keys::RIGHT,
            pressed: keys::A,
        },
        ..Pretend::default()
    };
    runner.frame(&mut device);

    let mut expected_in = Inputs::default();
    expected_in.players[0].axis = [1, 0];
    expected_in.players[0].buttons = buttons::ACTION;
    session.step(&expected_in);
    assert_eq!(runner.session().hash(), session.hash());
    assert!(device.ppu.apu.pulse1_triggered());
    let x_frame1 = device.ppu.oam[0].x;

    // Frame 2: advance clock 16_667 us, keep moving right -> OAM sprite X advances by 4 px!
    device.advance_micros(16_667);
    device.buttons = Buttons {
        held: keys::RIGHT,
        pressed: 0,
    };
    runner.frame(&mut device);
    assert_eq!(device.ppu.oam[0].x, x_frame1 + 4);

    // Suspend triggers `BACKGROUNDED` tick which saves to `slot_a` in SRAM.
    runner.suspend(&mut device);
    assert_eq!(runner.session().state().suspended_count, 1);

    // Resume and move further right, then press SELECT (`BACK`) to reload `slot_a`.
    device.advance_micros(16_667);
    device.buttons = Buttons {
        held: keys::RIGHT,
        pressed: 0,
    };
    runner.frame(&mut device);
    assert_eq!(runner.session().state().x, 12);

    device.advance_micros(16_667);
    device.buttons = Buttons {
        held: 0,
        pressed: keys::SELECT,
    };
    runner.frame(&mut device);
    assert_eq!(runner.session().state().x, 8);
}

#[test]
fn direct_vblank_step_encodes_complete_abi_frame_without_device() {
    let mut runner = Runner::<TinyGame>::new(TinyConfig { step_px: 6 }, 3).unwrap();
    let mut abi = vec![0u8; ABI_BYTES];

    runner.vblank_step(keys::RIGHT | keys::A, &mut abi);
    let ppu = PpuState::read_abi(&abi).expect("ABI frame valid");
    assert!(ppu.oam[0].is_visible());
    assert_eq!(ppu.oam[0].x, 80 - 4 + 6 + 8);
    assert!(ppu.apu.pulse1_triggered());
}
