use fixed::{Fx, WorldPos};
use game::query::{Condition, Op, QueryError, count, spans};
use game::replay::{GameReplay, verify};
use game::session::{Session, SessionError};
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View, buttons};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Serialize, Deserialize, JsonSchema)]
struct SpanConfig {
    start_score: i64,
}

#[derive(Clone, Serialize)]
struct SpanState {
    score: [i64; 2],
    phase: &'static str,
}

struct SpanGame;

impl Game for SpanGame {
    type Config = SpanConfig;
    type State = SpanState;
    const NAME: &'static str = "span_query_test";
    const TICK_RATE: u32 = 60;

    fn init(config: &SpanConfig, _seed: u32) -> Result<SpanState, ConfigError> {
        Ok(SpanState {
            score: [config.start_score, 0],
            phase: "start",
        })
    }

    fn tick(state: &mut SpanState, inputs: &Inputs, ctx: &mut TickCtx) {
        state.score[0] += i64::from(inputs.players[0].axis[0]);
        if inputs.players[0].buttons & buttons::ACTION != 0 {
            state.phase = "over";
        } else if ctx.tick() == 0 && state.phase == "start" {
            state.phase = "play";
        }
    }

    fn hash(state: &SpanState, h: &mut StateHasher) {
        for s in state.score {
            h.write_u32(s as u32);
            h.write_u32((s >> 32) as u32);
        }
        for b in state.phase.as_bytes() {
            h.write_u32(u32::from(*b));
        }
    }

    fn draw(_state: &SpanState, _out: &mut DrawList) {}

    fn view(_state: &SpanState) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(9),
        }
    }
}

struct WrongSpanGame;

impl Game for WrongSpanGame {
    type Config = SpanConfig;
    type State = SpanState;
    const NAME: &'static str = "wrong_span_query_test";
    const TICK_RATE: u32 = 60;

    fn init(config: &SpanConfig, seed: u32) -> Result<SpanState, ConfigError> {
        SpanGame::init(config, seed)
    }

    fn tick(state: &mut SpanState, inputs: &Inputs, ctx: &mut TickCtx) {
        SpanGame::tick(state, inputs, ctx);
    }

    fn hash(state: &SpanState, h: &mut StateHasher) {
        SpanGame::hash(state, h);
    }

    fn draw(state: &SpanState, out: &mut DrawList) {
        SpanGame::draw(state, out);
    }

    fn view(state: &SpanState) -> View {
        SpanGame::view(state)
    }
}

fn step_input(dx: i8, action: bool) -> Inputs {
    let mut input = Inputs::default();
    input.players[0].axis[0] = dx;
    if action {
        input.players[0].buttons = buttons::ACTION;
    }
    input
}

/// Records an 11-step replay where `/score/0` goes 0, 1, 2, 3, 3, 2, 1, 2, 3, 4, 3, 2 across ticks 0..=11 and `/phase` is `"start"` at tick 0, `"play"` at ticks 1..=7, and `"over"` at ticks 8..=11.
fn sample_replay() -> GameReplay {
    let mut session = Session::<SpanGame>::new(SpanConfig { start_score: 0 }, 7, 10).unwrap();
    let script = [
        (1, false),
        (1, false),
        (1, false),
        (0, false),
        (-1, false),
        (-1, false),
        (1, false),
        (1, true),
        (1, false),
        (-1, false),
        (-1, false),
    ];
    for (dx, action) in script {
        session.step(&step_input(dx, action));
    }
    let replay = session.record();
    assert_eq!(verify::<SpanGame>(&replay).unwrap(), None);
    replay
}

#[test]
fn spans_finds_two_runs_single_ticks_and_boundary_ticks() {
    let replay = sample_replay();

    let ge_three = Condition::parse("/score/0 >= 3").unwrap();
    assert_eq!(
        spans::<SpanGame>(&replay, &ge_three).unwrap(),
        vec![3..=4, 8..=10]
    );

    let eq_two = Condition::parse("/score/0 == 2").unwrap();
    assert_eq!(
        spans::<SpanGame>(&replay, &eq_two).unwrap(),
        vec![2..=2, 5..=5, 7..=7, 11..=11]
    );

    let over = Condition::parse("/phase == \"over\"").unwrap();
    assert_eq!(spans::<SpanGame>(&replay, &over).unwrap(), vec![8..=11]);

    let start = Condition::parse("/phase == \"start\"").unwrap();
    assert_eq!(spans::<SpanGame>(&replay, &start).unwrap(), vec![0..=0]);

    let always = Condition::parse("/score/0 >= 0").unwrap();
    assert_eq!(spans::<SpanGame>(&replay, &always).unwrap(), vec![0..=11]);

    let never = Condition::parse("/score/0 >= 10").unwrap();
    assert!(spans::<SpanGame>(&replay, &never).unwrap().is_empty());

    let missing = Condition::parse("/does/not/exist == 1").unwrap();
    assert!(spans::<SpanGame>(&replay, &missing).unwrap().is_empty());

    let zero_steps = Session::<SpanGame>::new(SpanConfig { start_score: 5 }, 1, 10)
        .unwrap()
        .record();
    assert_eq!(
        spans::<SpanGame>(&zero_steps, &Condition::parse("/score/0 == 5").unwrap()).unwrap(),
        vec![0..=0]
    );
    assert!(
        spans::<SpanGame>(&zero_steps, &Condition::parse("/score/0 == 0").unwrap())
            .unwrap()
            .is_empty()
    );
}

#[test]
fn count_tallies_matching_ticks_including_endpoints() {
    let replay = sample_replay();

    assert_eq!(
        count::<SpanGame>(&replay, &Condition::parse("/score/0 >= 3").unwrap()).unwrap(),
        5
    );
    assert_eq!(
        count::<SpanGame>(&replay, &Condition::parse("/score/0 == 2").unwrap()).unwrap(),
        4
    );
    assert_eq!(
        count::<SpanGame>(&replay, &Condition::parse("/phase == \"over\"").unwrap()).unwrap(),
        4
    );
    assert_eq!(
        count::<SpanGame>(&replay, &Condition::parse("/phase == \"start\"").unwrap()).unwrap(),
        1
    );
    assert_eq!(
        count::<SpanGame>(&replay, &Condition::parse("/score/0 >= 0").unwrap()).unwrap(),
        12
    );
    assert_eq!(
        count::<SpanGame>(&replay, &Condition::parse("/score/0 >= 10").unwrap()).unwrap(),
        0
    );
    assert_eq!(
        count::<SpanGame>(&replay, &Condition::parse("/does/not/exist == 1").unwrap()).unwrap(),
        0
    );

    let zero_steps = Session::<SpanGame>::new(SpanConfig { start_score: 5 }, 1, 10)
        .unwrap()
        .record();
    assert_eq!(
        count::<SpanGame>(&zero_steps, &Condition::parse("/score/0 == 5").unwrap()).unwrap(),
        1
    );
    assert_eq!(
        count::<SpanGame>(&zero_steps, &Condition::parse("/score/0 == 0").unwrap()).unwrap(),
        0
    );
}

#[test]
fn spans_and_count_propagate_errors() {
    let replay = sample_replay();
    let cond = Condition::parse("/score/0 >= 3").unwrap();

    assert!(matches!(
        spans::<WrongSpanGame>(&replay, &cond),
        Err(QueryError::Session(SessionError::WrongGame { .. }))
    ));
    assert!(matches!(
        count::<WrongSpanGame>(&replay, &cond),
        Err(QueryError::Session(SessionError::WrongGame { .. }))
    ));

    let bad_ptr = Condition {
        pointer: "score/0".to_string(),
        op: Op::Eq,
        value: json!(0),
    };
    assert!(matches!(
        spans::<SpanGame>(&replay, &bad_ptr),
        Err(QueryError::InvalidCondition(_))
    ));
    assert!(matches!(
        count::<SpanGame>(&replay, &bad_ptr),
        Err(QueryError::InvalidCondition(_))
    ));

    let bad_order = Condition::parse("/phase >= 1").unwrap();
    assert!(matches!(
        spans::<SpanGame>(&replay, &bad_order),
        Err(QueryError::NonIntegerOrder { .. })
    ));
    assert!(matches!(
        count::<SpanGame>(&replay, &bad_order),
        Err(QueryError::NonIntegerOrder { .. })
    ));

    let bad_rhs = Condition::parse("/does/not/exist >= 1.5").unwrap();
    assert!(matches!(
        spans::<SpanGame>(&replay, &bad_rhs),
        Err(QueryError::NonIntegerOrder { .. })
    ));
    assert!(matches!(
        count::<SpanGame>(&replay, &bad_rhs),
        Err(QueryError::NonIntegerOrder { .. })
    ));

    // Even when tick 0 matches, spans and count step the full replay and report tick 1's bad hash.
    let at_zero = Condition::parse("/score/0 == 0").unwrap();
    let mut bad_hash = replay.clone();
    bad_hash.hashes[0] = "0000000000000000".to_string();
    assert!(matches!(
        spans::<SpanGame>(&bad_hash, &at_zero),
        Err(QueryError::StepFailed { tick: 1, .. })
    ));
    assert!(matches!(
        count::<SpanGame>(&bad_hash, &at_zero),
        Err(QueryError::StepFailed { tick: 1, .. })
    ));
}
