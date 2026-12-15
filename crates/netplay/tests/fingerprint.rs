//! Rollback netcode rule 18: deterministic seeded InputScript and fixed 120-tick fingerprint.

use fixed::{Fx, WorldPos};
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View, buttons};
use netplay::{FINGERPRINT_TICKS, InputScript, fingerprint};
use serde::Serialize;

#[derive(Clone, Debug, Default, Serialize)]
struct FpState {
    acc: u64,
    tick: u32,
}

struct FpGame;

impl Game for FpGame {
    type Config = u32;
    type State = FpState;
    const NAME: &'static str = "fp-probe";
    const TICK_RATE: u32 = 60;

    fn init(bias: &u32, seed: u32) -> Result<FpState, ConfigError> {
        Ok(FpState {
            acc: u64::from(*bias) ^ (u64::from(seed) << 32),
            tick: 0,
        })
    }

    fn tick(state: &mut FpState, inputs: &Inputs, ctx: &mut TickCtx) {
        for s in 0..4 {
            let p = inputs.players[s];
            let step = (p.axis[0] as i64).wrapping_mul(17)
                ^ (p.axis[1] as i64).wrapping_mul(31)
                ^ i64::from(p.buttons);
            state.acc = state
                .acc
                .wrapping_mul(6364136223846793005)
                .wrapping_add(step as u64)
                .wrapping_add(u64::from(ctx.tick()));
        }
        state.tick += 1;
    }

    fn hash(state: &FpState, h: &mut StateHasher) {
        h.write(&state.tick);
        h.write(&state.acc);
    }

    fn draw(_state: &FpState, _out: &mut DrawList) {}

    fn view(_state: &FpState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
}

#[test]
fn input_script_is_seeded_deterministic_and_exercises_every_part() {
    let a = InputScript::new(0x1234_5678_9abc_def0);
    let b = InputScript::new(0x1234_5678_9abc_def0);
    let c = InputScript::new(0x0fed_cba9_8765_4321);
    assert_eq!(a.seed(), 0x1234_5678_9abc_def0);

    let mut saw_axis = [false; 4];
    let mut saw_buttons = [false; 4];
    let mut saw_aim = [false; 4];
    let mut saw_pointer = [false; 4];
    let mut any_diff = false;

    for t in 0..FINGERPRINT_TICKS {
        for s in 0..4 {
            let sa = a.at(t, s);
            let sb = b.at(t, s);
            let sc = c.at(t, s);
            assert_eq!(sa, sb, "same seed must yield identical SlotInput");
            assert_eq!(sa, sa.clamped(), "script outputs must be canonical");
            assert_eq!(
                sa.player.buttons & (buttons::BACKGROUNDED | buttons::RESUMED),
                0
            );
            if sa != sc {
                any_diff = true;
            }
            if sa.player.axis != [0, 0] {
                saw_axis[s] = true;
            }
            if sa.player.buttons != 0 {
                saw_buttons[s] = true;
            }
            if sa.aim.is_some() {
                saw_aim[s] = true;
            }
            if sa.pointer.is_some() {
                saw_pointer[s] = true;
            }
        }
    }
    assert!(any_diff);
    assert_eq!(saw_axis, [true; 4]);
    assert_eq!(saw_buttons, [true; 4]);
    assert_eq!(saw_aim, [true; 4]);
    assert_eq!(saw_pointer, [true; 4]);
}

#[test]
fn fingerprint_is_deterministic_and_sensitive_to_config_and_seed() {
    let fp1 = fingerprint::<FpGame>(serde_json::json!(1u32), 42, None).unwrap();
    let fp1_again = fingerprint::<FpGame>(serde_json::json!(1u32), 42, None).unwrap();
    let fp_other_cfg = fingerprint::<FpGame>(serde_json::json!(2u32), 42, None).unwrap();
    let fp_other_seed = fingerprint::<FpGame>(serde_json::json!(1u32), 43, None).unwrap();
    assert_eq!(fp1, fp1_again);
    assert_ne!(fp1, fp_other_cfg);
    assert_ne!(fp1, fp_other_seed);
    assert!(fingerprint::<FpGame>(serde_json::json!("bad"), 42, None).is_err());
}
