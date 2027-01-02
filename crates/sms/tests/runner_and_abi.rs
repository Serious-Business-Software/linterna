//! `sms::Runner`, `Pretend` device, 60 Hz NTSC `Pace`, and compact fixed-size `ABI_BYTES` delta serialization tests.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{
    Color, ConfigError, DrawItem, DrawList, Game, Inputs, Screen, Space, StateHasher, TickCtx,
};
use serde::{Deserialize, Serialize};
use sms::abi::{ABI_BYTES, read_abi};
use sms::prelude::*;
use sms::{CartridgeRunner, Pace, Pretend, Runner};

#[derive(Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
struct MiniConfig;

#[derive(Clone, Default, Serialize, Deserialize)]
struct MiniState {
    x: i32,
    paused: bool,
    edges: SmsPadEdges,
}

struct MiniSmsGame;

impl Game for MiniSmsGame {
    type Config = MiniConfig;
    type State = MiniState;
    const NAME: &'static str = "mini_sms";
    const TICK_RATE: u32 = 30;
    const SCREEN: Screen = Screen::new(256, 192);

    fn init(_: &MiniConfig, _: u32) -> Result<MiniState, ConfigError> {
        Ok(MiniState {
            x: 40,
            paused: false,
            edges: SmsPadEdges::default(),
        })
    }

    fn tick(state: &mut MiniState, inputs: &Inputs, ctx: &mut TickCtx) {
        state.edges.update(inputs);
        let just = state.edges.pressed(0);
        if just.pause {
            state.paused = !state.paused;
            ctx.emit("pause", 0, 0);
        }
        if state.paused {
            return;
        }
        let p1 = SmsPad::of(inputs, 0);
        if p1.right {
            state.x += 4;
        }
        if just.button_1 {
            ctx.emit("shoot", 0, state.x);
        }
    }

    fn hash(state: &MiniState, h: &mut StateHasher) {
        h.write_i32(state.x);
        h.write_u32(u32::from(state.paused));
        state.edges.hash_into(h);
    }

    fn draw(state: &MiniState, out: &mut DrawList) {
        out.push_in(
            Space::Screen,
            1,
            false,
            DrawItem::Rect {
                center: WorldPos::from_units(Fx::from_int(state.x + 4), Fx::from_int(100)),
                half: Vec2Fx::new(Fx::from_int(4), Fx::from_int(4)),
                color: Color::Cyan,
            },
        );
    }
}

#[test]
fn pace_supports_60_30_20_15_and_10_hz_games_on_60_hz_ntsc_vblank() {
    for rate in [60, 30, 20, 15, 10] {
        let mut pace = Pace::new(rate).expect("supported SMS tick rate");
        assert_eq!(pace.refresh_rate(), 60);
        let mut total = 0;
        for _ in 0..60 {
            total += pace.vblank_ticks();
        }
        assert_eq!(total, rate, "60 NTSC VBlanks must run {rate} ticks");
    }
    assert!(Pace::new(45).is_none());
}

#[test]
fn runner_steps_game_on_pretend_device_and_round_trips_abi_delta_frames() {
    let mut runner = Runner::<MiniSmsGame>::new(MiniConfig, 7).unwrap();
    let mut pretend = Pretend::default();

    // First frame runs initial tick at x=40.
    assert!(runner.frame(&mut pretend));
    assert_eq!(runner.session().state().x, 40);

    // Hold P1 Right + press Button 1 across two 60 Hz refreshes (1 tick at 30 Hz).
    pretend.pad_1.right = true;
    pretend.pad_1.button_1 = true;
    pretend.clock += 16_667;
    runner.frame(&mut pretend);
    pretend.clock += 16_667;
    runner.frame(&mut pretend);

    assert_eq!(runner.session().state().x, 44);
    assert!(
        !pretend.psg_bytes.is_empty(),
        "shoot event must emit PSG bytes"
    );

    // Serialize ABI delta across two frames and decode back into VdpFrame!
    let mut abi_buf = vec![0u8; ABI_BYTES];
    runner.write_abi_delta(&mut abi_buf);
    let decoded = read_abi(&abi_buf).expect("valid ABI buffer");
    assert_eq!(decoded.sat_xn[0], 44);
    assert_eq!(decoded.sat_y[0], 96);

    // Trigger Pause via hardware step_vblank NMI flag and confirm x stops advancing while paused!
    let _ = runner.step_vblank(!0x08, 0xFF, true);
    let _ = runner.step_vblank(!0x08, 0xFF, false);
    assert!(runner.session().state().paused);
    let frozen_x = runner.session().state().x;
    let _ = runner.step_vblank(!0x08, 0xFF, false);
    let _ = runner.step_vblank(!0x08, 0xFF, false);
    assert_eq!(runner.session().state().x, frozen_x);

    // CartridgeRunner produces bit-for-bit identical VdpFrame and ABI deltas to Session-backed Runner!
    let mut r_full = Runner::<MiniSmsGame>::new(MiniConfig, 7).unwrap();
    let mut r_cart = CartridgeRunner::<MiniSmsGame>::new(MiniConfig, 7).unwrap();
    let mut abi_full = vec![0u8; ABI_BYTES];
    let mut abi_cart = vec![0u8; ABI_BYTES];
    for &(dc, dd, nmi) in &[
        (0xFFu8, 0xFFu8, false),
        (!0x18, 0xFF, false),
        (!0x08, 0xFF, false),
        (!0x08, 0xFF, true),
        (!0x08, 0xFF, false),
    ] {
        let f1 = r_full.step_vblank(dc, dd, nmi).clone();
        let f2 = r_cart.step_vblank(dc, dd, nmi).clone();
        assert_eq!(f1, f2);
        r_full.write_abi_delta(&mut abi_full);
        r_cart.write_abi_delta(&mut abi_cart);
        assert_eq!(abi_full, abi_cart);
    }
}
