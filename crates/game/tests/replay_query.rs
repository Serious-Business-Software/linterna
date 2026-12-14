use fixed::{Fx, WorldPos};
use game::launch::{LaunchContext, LocalDate};
use game::query::{Condition, Op, QueryError, first_tick};
use game::replay::{GAME_REPLAY_LAUNCH_VERSION, GameReplay, verify};
use game::session::{Session, SessionError};
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View, buttons};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize, JsonSchema)]
struct MiniConfig {
    start_score: i64,
}

#[derive(Clone, Serialize)]
struct MiniState {
    score: [i64; 2],
    phase: &'static str,
    active: bool,
    big: u64,
    entry: u32,
    opt: Option<i64>,
    tags: BTreeMap<String, i64>,
}

struct MiniGame;

impl Game for MiniGame {
    type Config = MiniConfig;
    type State = MiniState;
    const NAME: &'static str = "mini_query_test";
    const TICK_RATE: u32 = 60;

    fn init(config: &MiniConfig, _seed: u32) -> Result<MiniState, ConfigError> {
        let mut tags = BTreeMap::new();
        tags.insert(String::new(), 55);
        tags.insert("a/b".to_string(), 11);
        tags.insert("c~d".to_string(), 22);
        tags.insert("~1".to_string(), 33);
        tags.insert("/".to_string(), 44);
        tags.insert("a=b".to_string(), 7);
        tags.insert("a!=b".to_string(), 9);
        tags.insert("a~2b".to_string(), 1);
        Ok(MiniState {
            score: [config.start_score, 0],
            phase: "start",
            active: config.start_score >= 3,
            big: u64::MAX,
            entry: 0,
            opt: None,
            tags,
        })
    }

    fn init_launched(
        config: &MiniConfig,
        seed: u32,
        launch: &LaunchContext,
    ) -> Result<MiniState, ConfigError> {
        let mut state = Self::init(config, seed)?;
        state.entry = launch.entry;
        Ok(state)
    }

    fn tick(state: &mut MiniState, inputs: &Inputs, ctx: &mut TickCtx) {
        state.score[0] = state.score[0].saturating_add(i64::from(inputs.players[0].axis[0]));
        state.score[1] = state.score[1].saturating_add(i64::from(inputs.players[0].axis[1]));
        state.active = state.score[0] >= 3;
        if inputs.players[0].buttons & buttons::ACTION != 0 {
            state.phase = "over";
            state.opt = Some(10);
        } else if ctx.tick() == 0 && state.phase == "start" {
            state.phase = "play";
        }
    }

    fn hash(state: &MiniState, h: &mut StateHasher) {
        for s in state.score {
            h.write_u32(s as u32);
            h.write_u32((s >> 32) as u32);
        }
        for b in state.phase.as_bytes() {
            h.write_u32(u32::from(*b));
        }
        h.write_u32(u32::from(state.active));
        h.write_u32(state.big as u32);
        h.write_u32((state.big >> 32) as u32);
        h.write_u32(state.entry);
        match state.opt {
            Some(v) => {
                h.write_u32(1);
                h.write_u32(v as u32);
            }
            None => h.write_u32(0),
        }
    }

    fn draw(_state: &MiniState, _out: &mut DrawList) {}

    fn view(_state: &MiniState) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(9),
        }
    }
}

struct OtherGame;

impl Game for OtherGame {
    type Config = MiniConfig;
    type State = MiniState;
    const NAME: &'static str = "other_query_test";
    const TICK_RATE: u32 = 60;

    fn init(config: &MiniConfig, seed: u32) -> Result<MiniState, ConfigError> {
        MiniGame::init(config, seed)
    }

    fn tick(state: &mut MiniState, inputs: &Inputs, ctx: &mut TickCtx) {
        MiniGame::tick(state, inputs, ctx);
    }

    fn hash(state: &MiniState, h: &mut StateHasher) {
        MiniGame::hash(state, h);
    }

    fn draw(state: &MiniState, out: &mut DrawList) {
        MiniGame::draw(state, out);
    }

    fn view(state: &MiniState) -> View {
        MiniGame::view(state)
    }
}

#[derive(Clone, Serialize)]
struct BadJsonState {
    bad_map: BTreeMap<(i32, i32), i32>,
}

struct BadJsonGame;

impl Game for BadJsonGame {
    type Config = MiniConfig;
    type State = BadJsonState;
    const NAME: &'static str = "bad_json_query_test";
    const TICK_RATE: u32 = 60;

    fn init(config: &MiniConfig, _seed: u32) -> Result<BadJsonState, ConfigError> {
        let mut bad_map = BTreeMap::new();
        if config.start_score == 0 {
            bad_map.insert((1, 2), 3);
        }
        Ok(BadJsonState { bad_map })
    }

    fn tick(state: &mut BadJsonState, inputs: &Inputs, _ctx: &mut TickCtx) {
        if inputs.players[0].buttons & buttons::ACTION != 0 {
            state.bad_map.insert((1, 2), 3);
        }
    }

    fn hash(state: &BadJsonState, h: &mut StateHasher) {
        h.write_u32(state.bad_map.len() as u32);
    }

    fn draw(_state: &BadJsonState, _out: &mut DrawList) {}

    fn view(_state: &BadJsonState) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(9),
        }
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

/// Records an 11-step replay where `/score/0` goes 0, 1, 2, 3, 3, 2, 1, 2, 3, 4, 3, 2 across ticks 0..=11, `/phase` is `"start"` at tick 0, `"play"` at ticks 1..=7, and `"over"` at ticks 8..=11, and `/opt` is `null` at ticks 0..=7 and `10` at ticks 8..=11.
fn sample_replay() -> GameReplay {
    let mut session = Session::<MiniGame>::new(MiniConfig { start_score: 0 }, 7, 10).unwrap();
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
    assert_eq!(verify::<MiniGame>(&replay).unwrap(), None);
    replay
}

#[test]
fn first_tick_found_and_not_found() {
    let replay = sample_replay();
    let reached_three = Condition::parse("/score/0 >= 3").unwrap();
    assert_eq!(
        first_tick::<MiniGame>(&replay, &reached_three).unwrap(),
        Some(3)
    );

    let at_zero = Condition::parse("/score/0 == 0").unwrap();
    assert_eq!(first_tick::<MiniGame>(&replay, &at_zero).unwrap(), Some(0));

    let at_peak = Condition::parse("/score/0 > 3").unwrap();
    assert_eq!(first_tick::<MiniGame>(&replay, &at_peak).unwrap(), Some(9));

    let never = Condition::parse("/score/0 >= 10").unwrap();
    assert_eq!(first_tick::<MiniGame>(&replay, &never).unwrap(), None);

    let zero_steps = Session::<MiniGame>::new(MiniConfig { start_score: 5 }, 1, 10)
        .unwrap()
        .record();
    assert_eq!(
        first_tick::<MiniGame>(&zero_steps, &Condition::parse("/score/0 == 5").unwrap()).unwrap(),
        Some(0)
    );

    let mut two_steps = Session::<MiniGame>::new(MiniConfig { start_score: 0 }, 1, 10).unwrap();
    two_steps.step(&step_input(1, false));
    two_steps.step(&step_input(1, false));
    let two_steps_replay = two_steps.record();
    assert_eq!(
        first_tick::<MiniGame>(
            &two_steps_replay,
            &Condition::parse("/score/0 == 2").unwrap()
        )
        .unwrap(),
        Some(2)
    );

    // Stops stepping as soon as a match is found, before a later tick's bad hash is reached.
    let mut bad_later_hash = replay.clone();
    bad_later_hash.hashes[0] = "0000000000000000".to_string();
    assert_eq!(
        first_tick::<MiniGame>(&bad_later_hash, &at_zero).unwrap(),
        Some(0)
    );
}

#[test]
fn eq_and_ne_exact_json_non_numbers_and_root_pointer() {
    let replay = sample_replay();

    let over = Condition::parse("/phase == \"over\"").unwrap();
    assert_eq!(first_tick::<MiniGame>(&replay, &over).unwrap(), Some(8));

    let left_start = Condition::parse("/phase != \"start\"").unwrap();
    assert_eq!(
        first_tick::<MiniGame>(&replay, &left_start).unwrap(),
        Some(1)
    );

    let active = Condition::parse("/active == true").unwrap();
    assert_eq!(first_tick::<MiniGame>(&replay, &active).unwrap(), Some(3));

    let pair = Condition::parse("/score == [4, 0]").unwrap();
    assert_eq!(first_tick::<MiniGame>(&replay, &pair).unwrap(), Some(9));

    // Exact JSON comparison distinguishes integer 3 from float 3.0.
    assert_eq!(
        first_tick::<MiniGame>(&replay, &Condition::parse("/score/0 == 3.0").unwrap()).unwrap(),
        None
    );
    assert_eq!(
        first_tick::<MiniGame>(&replay, &Condition::parse("/score/0 != 3.0").unwrap()).unwrap(),
        Some(0)
    );

    let tick0_json = Session::<MiniGame>::new(MiniConfig { start_score: 0 }, 7, 10)
        .unwrap()
        .state_json()
        .unwrap();
    let root_eq = Condition {
        pointer: String::new(),
        op: Op::Eq,
        value: tick0_json.clone(),
    };
    assert_eq!(first_tick::<MiniGame>(&replay, &root_eq).unwrap(), Some(0));

    let root_ne = Condition {
        pointer: String::new(),
        op: Op::Ne,
        value: tick0_json,
    };
    assert_eq!(first_tick::<MiniGame>(&replay, &root_ne).unwrap(), Some(1));
}

#[test]
fn rfc6901_escaped_empty_and_operator_char_keys_evaluate() {
    let replay = sample_replay();

    assert_eq!(
        first_tick::<MiniGame>(&replay, &Condition::parse("/tags/ == 55").unwrap()).unwrap(),
        Some(0)
    );
    assert_eq!(
        first_tick::<MiniGame>(&replay, &Condition::parse("/tags/a~1b == 11").unwrap()).unwrap(),
        Some(0)
    );
    assert_eq!(
        first_tick::<MiniGame>(&replay, &Condition::parse("/tags/c~0d == 22").unwrap()).unwrap(),
        Some(0)
    );
    // RFC 6901 decodes ~1 before ~0 so "~01" becomes literal "~1" (33), not "/" (44).
    assert_eq!(
        first_tick::<MiniGame>(&replay, &Condition::parse("/tags/~01 == 33").unwrap()).unwrap(),
        Some(0)
    );
    assert_eq!(
        first_tick::<MiniGame>(&replay, &Condition::parse("/tags/~1 == 44").unwrap()).unwrap(),
        Some(0)
    );
    assert_eq!(
        first_tick::<MiniGame>(&replay, &Condition::parse("/tags/a=b == 7").unwrap()).unwrap(),
        Some(0)
    );
    assert_eq!(
        first_tick::<MiniGame>(&replay, &Condition::parse("/tags/a!=b == 9").unwrap()).unwrap(),
        Some(0)
    );
}

#[test]
fn ordered_comparisons_cover_boundaries_and_extreme_integers() {
    // Score sequence: tick 0 -> 3, tick 1 -> 2, tick 2 -> 1.
    let mut descending = Session::<MiniGame>::new(MiniConfig { start_score: 3 }, 2, 10).unwrap();
    descending.step(&step_input(-1, false));
    descending.step(&step_input(-1, false));
    let desc_replay = descending.record();

    // Lt: skips equality at tick 0 (3 < 3 is false), matches at tick 1 (2 < 3), never matches < 1.
    assert_eq!(
        first_tick::<MiniGame>(&desc_replay, &Condition::parse("/score/0 < 3").unwrap()).unwrap(),
        Some(1)
    );
    assert_eq!(
        first_tick::<MiniGame>(&desc_replay, &Condition::parse("/score/0 < 1").unwrap()).unwrap(),
        None
    );

    // Le: matches strictly less (3 <= 4 at tick 0), skips greater (3 <= 2) and matches equality at tick 1, never matches <= 0.
    assert_eq!(
        first_tick::<MiniGame>(&desc_replay, &Condition::parse("/score/0 <= 4").unwrap()).unwrap(),
        Some(0)
    );
    assert_eq!(
        first_tick::<MiniGame>(&desc_replay, &Condition::parse("/score/0 <= 2").unwrap()).unwrap(),
        Some(1)
    );
    assert_eq!(
        first_tick::<MiniGame>(&desc_replay, &Condition::parse("/score/0 <= 0").unwrap()).unwrap(),
        None
    );

    // Ge: matches strictly greater (3 >= 2 at tick 0) as well as equality (3 >= 3 at tick 0), never matches >= 4.
    assert_eq!(
        first_tick::<MiniGame>(&desc_replay, &Condition::parse("/score/0 >= 2").unwrap()).unwrap(),
        Some(0)
    );
    assert_eq!(
        first_tick::<MiniGame>(&desc_replay, &Condition::parse("/score/0 >= 3").unwrap()).unwrap(),
        Some(0)
    );
    assert_eq!(
        first_tick::<MiniGame>(&desc_replay, &Condition::parse("/score/0 >= 4").unwrap()).unwrap(),
        None
    );

    let mut extreme = Session::<MiniGame>::new(
        MiniConfig {
            start_score: i64::MIN,
        },
        3,
        10,
    )
    .unwrap();
    extreme.step(&step_input(1, false));
    let replay = extreme.record();

    assert_eq!(
        first_tick::<MiniGame>(
            &replay,
            &Condition::parse("/score/0 <= -9223372036854775808").unwrap()
        )
        .unwrap(),
        Some(0)
    );
    assert_eq!(
        first_tick::<MiniGame>(
            &replay,
            &Condition::parse("/score/0 > -9223372036854775808").unwrap()
        )
        .unwrap(),
        Some(1)
    );
    assert_eq!(
        first_tick::<MiniGame>(
            &replay,
            &Condition::parse("/score/0 < 18446744073709551615").unwrap()
        )
        .unwrap(),
        Some(0)
    );
    assert_eq!(
        first_tick::<MiniGame>(
            &replay,
            &Condition::parse("/score/0 > 18446744073709551615").unwrap()
        )
        .unwrap(),
        None
    );
    assert_eq!(
        first_tick::<MiniGame>(
            &replay,
            &Condition::parse("/big > -9223372036854775808").unwrap()
        )
        .unwrap(),
        Some(0)
    );
    assert_eq!(
        first_tick::<MiniGame>(
            &replay,
            &Condition::parse("/big < -9223372036854775808").unwrap()
        )
        .unwrap(),
        None
    );
    assert_eq!(
        first_tick::<MiniGame>(
            &replay,
            &Condition::parse("/big >= 18446744073709551615").unwrap()
        )
        .unwrap(),
        Some(0)
    );
}

#[test]
fn null_field_is_distinct_from_missing_pointer() {
    let replay = sample_replay();

    assert_eq!(
        first_tick::<MiniGame>(&replay, &Condition::parse("/opt == null").unwrap()).unwrap(),
        Some(0)
    );
    assert_eq!(
        first_tick::<MiniGame>(&replay, &Condition::parse("/opt != null").unwrap()).unwrap(),
        Some(8)
    );
    assert!(matches!(
        first_tick::<MiniGame>(&replay, &Condition::parse("/opt >= 0").unwrap()),
        Err(QueryError::NonIntegerOrder { .. })
    ));

    // A missing pointer is false for every operator, including comparisons with null.
    for text in [
        "/does/not/exist == 1",
        "/does/not/exist != 1",
        "/does/not/exist == null",
        "/does/not/exist != null",
        "/score/99 >= 0",
    ] {
        let cond = Condition::parse(text).unwrap();
        assert_eq!(
            first_tick::<MiniGame>(&replay, &cond).unwrap(),
            None,
            "missing pointer condition {text:?} should be false"
        );
    }
}

#[test]
fn direct_condition_validates_pointer_syntax() {
    let replay = sample_replay();

    let no_slash = Condition {
        pointer: "score/0".to_string(),
        op: Op::Eq,
        value: json!(0),
    };
    assert!(matches!(
        first_tick::<MiniGame>(&replay, &no_slash),
        Err(QueryError::InvalidCondition(_))
    ));

    // State contains literal key "a~2b", so an unvalidated pointer would produce a false positive.
    let bad_escape = Condition {
        pointer: "/tags/a~2b".to_string(),
        op: Op::Eq,
        value: json!(1),
    };
    assert!(matches!(
        first_tick::<MiniGame>(&replay, &bad_escape),
        Err(QueryError::InvalidCondition(_))
    ));

    let trailing_tilde = Condition {
        pointer: "/tags/a~".to_string(),
        op: Op::Eq,
        value: json!(1),
    };
    assert!(matches!(
        first_tick::<MiniGame>(&replay, &trailing_tilde),
        Err(QueryError::InvalidCondition(_))
    ));
}

#[test]
fn ordered_comparison_on_non_integer_gives_error() {
    let replay = sample_replay();

    for (op, expected_symbol) in [
        (Op::Eq, "=="),
        (Op::Ne, "!="),
        (Op::Lt, "<"),
        (Op::Le, "<="),
        (Op::Gt, ">"),
        (Op::Ge, ">="),
    ] {
        assert_eq!(op.to_string(), expected_symbol);
    }

    for (text, expected_op, expected_substr) in [
        ("/phase >= 1", ">= ", "state is \"start\""),
        ("/active < 2", "< ", "state is false"),
        ("/score/0 >= 1.5", ">= ", "integer condition value"),
        ("/score/0 >= 3.0", ">= ", "integer condition value"),
        ("/score/0 <= null", "<= ", "integer condition value"),
        (
            "/score/0 < 18446744073709551616",
            "< ",
            "integer condition value",
        ),
        ("/does/not/exist > 1.5", "> ", "integer condition value"),
    ] {
        let cond = Condition::parse(text).unwrap();
        let err = first_tick::<MiniGame>(&replay, &cond).expect_err(text);
        assert!(
            matches!(err, QueryError::NonIntegerOrder { .. }),
            "expected NonIntegerOrder for {text:?}, got {err:?}"
        );
        let msg = err.to_string();
        assert!(
            msg.contains(expected_op) && msg.contains(expected_substr),
            "error {msg:?} for {text:?} did not mention {expected_op:?} and {expected_substr:?}"
        );
    }

    let string_rhs = Condition {
        pointer: "/score/0".to_string(),
        op: Op::Gt,
        value: json!("3"),
    };
    let err = first_tick::<MiniGame>(&replay, &string_rhs).unwrap_err();
    assert!(matches!(err, QueryError::NonIntegerOrder { .. }));
    assert!(err.to_string().contains("> "));
    assert!(err.to_string().contains("integer condition value"));
}

#[test]
fn condition_parse_good_and_bad_input() {
    let good_cases = [
        ("/score/0 >= 3", "/score/0", Op::Ge, json!(3)),
        ("  /phase == \"over\"  ", "/phase", Op::Eq, json!("over")),
        ("/score/0!=-1", "/score/0", Op::Ne, json!(-1)),
        ("/score/0>= 3", "/score/0", Op::Ge, json!(3)),
        ("/a/b < 5", "/a/b", Op::Lt, json!(5)),
        ("/a/b <= 5", "/a/b", Op::Le, json!(5)),
        ("/a/b > 5", "/a/b", Op::Gt, json!(5)),
        ("/msg == \"a >= b\"", "/msg", Op::Eq, json!("a >= b")),
        ("/msg==\"a >= b\"", "/msg", Op::Eq, json!("a >= b")),
        ("/a==[1, 2]", "/a", Op::Eq, json!([1, 2])),
        ("/a=={\"x\": 1}", "/a", Op::Eq, json!({"x": 1})),
        ("/ == 1", "/", Op::Eq, json!(1)),
        ("/a=b == 1", "/a=b", Op::Eq, json!(1)),
        ("/a!=b == 1", "/a!=b", Op::Eq, json!(1)),
        ("/a<b <= 1", "/a<b", Op::Le, json!(1)),
        ("/a>b > 1", "/a>b", Op::Gt, json!(1)),
        ("/a~1b/c~0d == 1", "/a~1b/c~0d", Op::Eq, json!(1)),
    ];
    for (text, pointer, op, value) in good_cases {
        assert_eq!(
            Condition::parse(text).unwrap(),
            Condition {
                pointer: pointer.to_string(),
                op,
                value,
            },
            "failed to parse {text:?}"
        );
    }

    let bad_cases = [
        ("", "empty"),
        ("   ", "empty"),
        (">= 3", "pointer"),
        ("score/0 >= 3", "start with '/'"),
        ("/a~2b == 1", "escape"),
        ("/a~ == 1", "escape"),
        ("/score/0", "operator"),
        ("/score/0 not == 3", "unknown operator \"not\""),
        ("/score/0 + 1 == 4", "unknown operator \"+\""),
        ("/score/0 and /score/1 == 4", "unknown operator \"and\""),
        ("/player name == \"alice\"", "unknown operator \"name\""),
        ("/tags/a=b bad 7", "unknown operator \"bad\""),
        ("/tags/a!=b == not_json", "invalid JSON value \"not_json\""),
        ("/score/0==1 2", "invalid JSON value \"1 2\""),
        ("/score/0 = 3", "unknown operator \"=\""),
        ("/score/0= 3", "unknown operator \"=\""),
        ("/a=b = 3", "unknown operator \"=\""),
        ("/score/0 === 3", "unknown operator \"===\""),
        ("/score/0=== 3", "unknown operator \"===\""),
        ("/score/0 <> 3", "unknown operator \"<>\""),
        ("/score/0<> 3", "unknown operator \"<>\""),
        ("/score/0 => 3", "unknown operator \"=>\""),
        ("/score/0=> 3", "unknown operator \"=>\""),
        ("/score/0 =< 3", "unknown operator \"=<\""),
        ("/score/0 !== 3", "unknown operator \"!==\""),
        ("/score/0!== 3", "unknown operator \"!==\""),
        ("/score/0! 3", "unknown operator \"!\""),
        ("/score/0 eq 3", "unknown operator \"eq\""),
        ("/score/0 >=", "missing JSON value"),
        ("/score/0 == not_json", "invalid JSON value"),
        ("/score/0>= not_json", "invalid JSON value"),
        ("/score/0 == 1 2", "invalid JSON value"),
    ];
    for (text, expected_substr) in bad_cases {
        let err = Condition::parse(text).expect_err(text);
        assert!(
            matches!(err, QueryError::InvalidCondition(_)),
            "input {text:?} gave unexpected error {err:?}"
        );
        let msg = err.to_string();
        assert!(
            msg.contains(expected_substr),
            "input {text:?} error {msg:?} did not mention {expected_substr:?}"
        );
    }
}

#[test]
fn version2_launch_replay_and_empty_hashes_work() {
    let launch = LaunchContext {
        date: LocalDate::new(2026, 12, 14),
        entry: 42,
        ..LaunchContext::default()
    };
    let mut launched =
        Session::<MiniGame>::launched(MiniConfig { start_score: 0 }, 9, launch, 10).unwrap();
    launched.step(&step_input(1, false));
    let v2_replay = launched.record();
    assert_eq!(v2_replay.version, GAME_REPLAY_LAUNCH_VERSION);

    assert_eq!(
        first_tick::<MiniGame>(&v2_replay, &Condition::parse("/entry == 42").unwrap()).unwrap(),
        Some(0)
    );
    assert_eq!(
        first_tick::<MiniGame>(&v2_replay, &Condition::parse("/score/0 == 1").unwrap()).unwrap(),
        Some(1)
    );

    let mut no_hashes = sample_replay();
    no_hashes.hashes.clear();
    assert_eq!(
        first_tick::<MiniGame>(&no_hashes, &Condition::parse("/score/0 >= 3").unwrap()).unwrap(),
        Some(3)
    );
}

#[test]
fn wrong_game_version_hash_and_state_json_give_errors() {
    let replay = sample_replay();
    let cond = Condition::parse("/score/0 >= 3").unwrap();

    match first_tick::<OtherGame>(&replay, &cond) {
        Err(QueryError::Session(SessionError::WrongGame { expected, found })) => {
            assert_eq!(expected, "other_query_test");
            assert_eq!(found, "mini_query_test");
        }
        other => panic!("expected WrongGame, got {other:?}"),
    }

    let mut bad_version = replay.clone();
    bad_version.version = 99;
    assert!(matches!(
        first_tick::<MiniGame>(&bad_version, &cond),
        Err(QueryError::Session(SessionError::Version(99)))
    ));

    let mut bad_hash = replay.clone();
    bad_hash.hashes[0] = "0000000000000000".to_string();
    let err = first_tick::<MiniGame>(&bad_hash, &cond).unwrap_err();
    assert!(matches!(err, QueryError::StepFailed { tick: 1, .. }));
    assert!(err.to_string().contains("state hash mismatch"));

    let mut bad_hex = replay.clone();
    bad_hex.hashes[0] = "zz".to_string();
    let err = first_tick::<MiniGame>(&bad_hex, &cond).unwrap_err();
    assert!(matches!(err, QueryError::StepFailed { tick: 1, .. }));
    assert!(err.to_string().contains("16 hex digits"));

    let mut short_hashes = replay.clone();
    short_hashes.hashes.pop();
    let err = first_tick::<MiniGame>(&short_hashes, &cond).unwrap_err();
    assert!(matches!(err, QueryError::StepFailed { tick: 0, .. }));
    assert!(err.to_string().contains("different lengths"));

    let mut long_hashes = replay.clone();
    long_hashes.hashes.push("0000000000000000".to_string());
    let err = first_tick::<MiniGame>(&long_hashes, &cond).unwrap_err();
    assert!(matches!(err, QueryError::StepFailed { tick: 0, .. }));
    assert!(err.to_string().contains("different lengths"));

    let mut zero_step_extra_hash = Session::<MiniGame>::new(MiniConfig { start_score: 0 }, 1, 10)
        .unwrap()
        .record();
    zero_step_extra_hash
        .hashes
        .push("0000000000000000".to_string());
    let err = first_tick::<MiniGame>(&zero_step_extra_hash, &cond).unwrap_err();
    assert!(matches!(err, QueryError::StepFailed { tick: 0, .. }));
    assert!(err.to_string().contains("different lengths"));

    let bad_json_tick0 = Session::<BadJsonGame>::new(MiniConfig { start_score: 0 }, 1, 10)
        .unwrap()
        .record();
    let err = first_tick::<BadJsonGame>(&bad_json_tick0, &cond).unwrap_err();
    assert!(matches!(err, QueryError::StepFailed { tick: 0, .. }));
    assert!(err.to_string().contains("step failed at tick 0"));

    let mut bad_json_tick1_session =
        Session::<BadJsonGame>::new(MiniConfig { start_score: 1 }, 1, 10).unwrap();
    bad_json_tick1_session.step(&step_input(0, true));
    let bad_json_tick1 = bad_json_tick1_session.record();
    let err = first_tick::<BadJsonGame>(&bad_json_tick1, &cond).unwrap_err();
    assert!(matches!(err, QueryError::StepFailed { tick: 1, .. }));
    assert!(err.to_string().contains("step failed at tick 1"));
}
