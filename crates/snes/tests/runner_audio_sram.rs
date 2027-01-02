//! TDD tests for `snes::Runner`, `Pretend` device, SPC700 audio command synthesis, and battery-backed SRAM saves.

use serde::{Deserialize, Serialize};
use snes::prelude::*;
use snes::pretend::Pretend;
use snes::sram::Sram;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
struct MiniConfig {
    start_x: i32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct MiniState {
    x: i32,
    shots: u32,
    edges: ButtonEdges,
}

struct MiniGame;

impl Game for MiniGame {
    type Config = MiniConfig;
    type State = MiniState;
    const NAME: &'static str = "mini_snes";
    const TICK_RATE: u32 = 60;
    const SCREEN: Screen = Screen {
        size: [256, 224],
        ..Screen::LANDSCAPE
    };

    fn init(config: &MiniConfig, _seed: u32) -> Result<MiniState, ConfigError> {
        if config.start_x < 0 || config.start_x > 240 {
            return Err(ConfigError::Invalid {
                field: "start_x".into(),
                problem: "out of bounds".into(),
            });
        }
        Ok(MiniState {
            x: config.start_x,
            shots: 0,
            edges: ButtonEdges::default(),
        })
    }

    fn tick(state: &mut MiniState, inputs: &Inputs, ctx: &mut TickCtx) {
        state.edges.update(inputs);
        state.x = (state.x + i32::from(inputs.players[0].axis[0]) * 4).clamp(8, 248);
        if state.edges.pressed(0, buttons::ACTION) {
            state.shots += 1;
            ctx.emit("laser", state.shots, 0);
        }
        if state.edges.pressed(0, buttons::START) {
            ctx.save_to(0);
        }
        if state.edges.pressed(0, buttons::BACK) {
            ctx.load_from(0);
        }
    }

    fn hash(state: &MiniState, h: &mut StateHasher) {
        h.write(&state.x);
        h.write(&state.shots);
        state.edges.hash_into(h);
    }

    fn draw(state: &MiniState, out: &mut DrawList) {
        out.push_in(
            Space::Screen,
            1,
            false,
            DrawItem::Rect {
                center: WorldPos::from_units(Fx::from_int(state.x), Fx::from_int(120)),
                half: Vec2Fx::new(Fx::from_int(6), Fx::from_int(6)),
                color: Color::Cyan,
            },
        );
        out.push_in(
            Space::Screen,
            2,
            false,
            DrawItem::Number {
                pos: WorldPos::from_units(Fx::from_int(24), Fx::from_int(12)),
                value: state.shots,
                digit_height: Fx::from_int(8),
                color: Color::White,
            },
        );
    }
}

impl SaveGame for MiniGame {
    const SLOTS: &'static [&'static str] = &["slot_a"];
}

#[test]
fn runner_steps_game_projects_ppu_frame_emits_spc700_commands_and_persists_to_sram() {
    let mut device = Pretend::default();
    let mut runner = Runner::<MiniGame>::new(MiniConfig { start_x: 64 }, 7)
        .unwrap()
        .with_saves();

    // Frame 1: Hold Right + press A -> moves x to 68, shots = 1, emits SPC700 command!
    device.pads[0].held = snes::keys::RIGHT;
    device.pads[0].pressed = snes::keys::A;
    assert!(runner.frame(&mut device));
    assert_eq!(runner.session().state().x, 68);
    assert_eq!(runner.session().state().shots, 1);
    assert_eq!(device.audio.len(), 1);
    let cmd = device.audio[0];
    assert_ne!(cmd.seq, 0);
    assert!(cmd.volume > 0);
    assert!(cmd.pitch > 0);
    let ports = cmd.to_ports();
    assert_eq!(ports[0], cmd.seq);

    // Frame 2: Press START to save state (x=72, shots=1) into battery-backed SRAM!
    device.clock += 16_667;
    device.pads[0].pressed = snes::keys::START;
    runner.frame(&mut device);
    assert_eq!(runner.session().state().x, 72);
    assert!(
        device.sram.used_bytes() > 0,
        "SRAM holds serialized save slot"
    );

    // Frame 3: Move further right and fire again (x=76, shots=2).
    device.clock += 16_667;
    device.pads[0].pressed = snes::keys::A;
    runner.frame(&mut device);
    assert_eq!(runner.session().state().x, 76);
    assert_eq!(runner.session().state().shots, 2);

    // Frame 4: Press SELECT (mapped to BACK -> load_from(0)) to restore saved state from SRAM!
    device.clock += 16_667;
    device.pads[0].held = 0;
    device.pads[0].pressed = snes::keys::SELECT;
    runner.frame(&mut device);
    assert_eq!(runner.session().state().x, 72);
    assert_eq!(runner.session().state().shots, 1);

    // Also verify raw C-ABI `step_vblank(pad1, pad2)` and `dma_block_ptr()` layout!
    runner.step_vblank(u32::from(snes::keys::A | snes::keys::LEFT), 0, 1);
    assert_eq!(runner.session().state().x, 68);
    assert_eq!(runner.session().state().shots, 2);
    assert_eq!(
        runner.ppu_frame().dma_block_bytes().len(),
        snes::ppu::DMA_BLOCK_BYTES
    );
}

#[test]
fn sram_round_trips_raw_bytes_across_reboot() {
    let mut sram = Sram::new(8192);
    sram.write_slot("hero", "saved-json-payload").unwrap();
    assert_eq!(
        sram.read_slot("hero").unwrap().as_deref(),
        Some("saved-json-payload")
    );
    let raw = sram.as_bytes().to_vec();

    let restored = Sram::from_bytes(raw).unwrap();
    assert_eq!(
        restored.read_slot("hero").unwrap().as_deref(),
        Some("saved-json-payload")
    );
    assert_eq!(restored.list_slots().unwrap(), vec![String::from("hero")]);
}
