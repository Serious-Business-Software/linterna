//! DG-P (design-by-goals contract rule 8a, conformance test 0): an unrecorded session steps exactly like a
//! recorded one while keeping no logs, and replay conditions can be checked and evaluated on one state.

use fixed::{Fx, WorldPos};
use game::query::{Condition, Op, QueryError, first_tick};
use game::session::{Session, SessionError};
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View, buttons};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Serialize, Deserialize, JsonSchema)]
struct WalkConfig {
    speed: i32,
}

#[derive(Clone, Serialize)]
struct WalkState {
    x: i32,
    y: i32,
    jumps: u32,
    phase: &'static str,
}

struct Walk;

impl Game for Walk {
    type Config = WalkConfig;
    type State = WalkState;
    const NAME: &'static str = "dg_walk_test";
    const TICK_RATE: u32 = 60;

    fn init(config: &WalkConfig, _seed: u32) -> Result<WalkState, ConfigError> {
        ConfigError::range("speed", config.speed, 1, 9)?;
        Ok(WalkState {
            x: 0,
            y: 0,
            jumps: 0,
            phase: "play",
        })
    }

    fn tick(state: &mut WalkState, inputs: &Inputs, ctx: &mut TickCtx) {
        let p = inputs.players[0];
        state.x += i32::from(p.axis[0]) * 2 + (ctx.rand(1, 0) % 3) as i32 - 1;
        state.y += i32::from(p.axis[1]);
        if p.buttons & buttons::ACTION != 0 {
            state.jumps += 1;
            let at = WorldPos::from_units(Fx::from_int(state.x), Fx::from_int(state.y));
            ctx.emit_at("jump", state.jumps, state.x, at);
        }
        if ctx.tick().is_multiple_of(7) {
            ctx.emit("seven", ctx.tick(), state.y);
        }
        if state.jumps >= 50 {
            state.phase = "done";
        }
    }

    fn hash(state: &WalkState, h: &mut StateHasher) {
        h.write_u32(state.x as u32);
        h.write_u32(state.y as u32);
        h.write_u32(state.jumps);
    }

    fn draw(_state: &WalkState, _out: &mut DrawList) {}

    fn view(_state: &WalkState) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(9),
        }
    }
}

fn scripted(tick: u32) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].axis = [((tick / 13) % 3) as i8 - 1, ((tick / 29) % 3) as i8 - 1];
    if tick % 17 == 3 {
        inputs.players[0].buttons = buttons::ACTION;
    }
    inputs
}

#[test]
fn unrecorded_session_matches_a_recorded_one() {
    let mut recorded = Session::<Walk>::new(WalkConfig { speed: 2 }, 77, 60).unwrap();
    let mut bare = Session::<Walk>::unrecorded(WalkConfig { speed: 2 }, 77).unwrap();
    assert_eq!(bare.hash(), recorded.hash());
    assert!(bare.events().is_empty());
    assert_eq!(bare.snapshot_count(), 0);
    let mut saw_positions = 0;
    for tick in 0..2000 {
        let inputs = scripted(tick);
        assert_eq!(bare.step(&inputs), recorded.step(&inputs), "tick {tick}");
        assert_eq!(bare.tick_index(), recorded.tick_index());
        assert_eq!(bare.events(), recorded.events(), "tick {tick}");
        assert_eq!(bare.event_positions(), recorded.event_positions());
        saw_positions += bare.event_positions().len();
        assert_eq!(bare.state_json().unwrap(), recorded.state_json().unwrap());
    }
    assert!(saw_positions > 0);
    assert!(bare.recorded_inputs().is_empty());
    assert_eq!(bare.snapshot_count(), 0);
    bare.with_state(|s| s.x = 5);
    assert_eq!(bare.state().x, 5);
    assert_eq!(bare.snapshot_count(), 0);

    assert!(matches!(bare.try_record(), Err(SessionError::Unrecorded)));
    assert!(matches!(bare.seek(3), Err(SessionError::Unrecorded)));
    assert!(matches!(
        bare.seek_with(3, |_, _| true),
        Err(SessionError::Unrecorded)
    ));
    let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| bare.record()));
    let message = panic.unwrap_err();
    let text = message
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| message.downcast_ref::<&str>().map(|s| s.to_string()))
        .unwrap();
    assert!(text.contains("unrecorded"), "{text}");

    assert!(matches!(
        Session::<Walk>::unrecorded(WalkConfig { speed: 0 }, 1),
        Err(SessionError::Config(_))
    ));
}

#[test]
fn eval_agrees_with_first_tick() {
    let mut session = Session::<Walk>::new(WalkConfig { speed: 2 }, 5, 60).unwrap();
    for tick in 0..400 {
        session.step(&scripted(tick));
    }
    let replay = session.record();
    for text in [
        "/jumps >= 3",
        "/x > 10",
        "/x < -10",
        "/phase == \"done\"",
        "/phase != \"play\"",
        "/missing == 1",
        "/y <= -3",
    ] {
        let cond = Condition::parse(text).unwrap();
        cond.check().unwrap();
        let mut walk = Session::<Walk>::unrecorded(WalkConfig { speed: 2 }, 5).unwrap();
        let mut found = cond.eval(&walk.state_json().unwrap()).unwrap().then_some(0);
        for tick in 0..400 {
            if found.is_some() {
                break;
            }
            walk.step(&scripted(tick));
            if cond.eval(&walk.state_json().unwrap()).unwrap() {
                found = Some(tick + 1);
            }
        }
        assert_eq!(found, first_tick::<Walk>(&replay, &cond).unwrap(), "{text}");
    }
    let order = Condition::parse("/phase >= 1").unwrap();
    order.check().unwrap();
    assert!(matches!(
        order.eval(&json!({"phase": "play"})),
        Err(QueryError::NonIntegerOrder { .. })
    ));
}

#[test]
fn check_refuses_what_first_tick_refuses() {
    for (pointer, op, value) in [
        ("score/0", Op::Eq, json!(0)),
        ("/tags/a~2b", Op::Eq, json!(1)),
        ("/tags/a~", Op::Eq, json!(1)),
    ] {
        let cond = Condition {
            pointer: pointer.to_string(),
            op,
            value,
        };
        assert!(matches!(cond.check(), Err(QueryError::InvalidCondition(_))));
    }
    for text in ["/score/0 >= 1.5", "/score/0 <= null", "/a > \"3\""] {
        let cond = Condition::parse(text).unwrap();
        assert!(matches!(
            cond.check(),
            Err(QueryError::NonIntegerOrder { .. })
        ));
    }
    for (text, expected) in [
        ("", "empty"),
        (">= 3", "pointer"),
        ("score/0 >= 3", "start with '/'"),
        ("/a~2b == 1", "escape"),
        ("/score/0", "operator"),
        ("/score/0 = 3", "unknown operator \"=\""),
        ("/score/0 >=", "missing JSON value"),
    ] {
        let err = Condition::parse(text).expect_err(text);
        assert!(err.to_string().contains(expected), "{text}: {err}");
    }
}
