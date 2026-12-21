use agent::{Command, Engine, ErrorCode, NoProgress, Registry, Response, entry, parse_command};
use fixed::{Fx, WorldPos};
use game::widget::{Anchor, Place, ui_tick};
use game::{
    ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, UiState, UiTree, View, WidgetId,
};
use pong::Pong;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

const MENU: WidgetId = WidgetId::of("menu", 0);
const PLAY: WidgetId = WidgetId::of("menu.play", 0);
const QUIT: WidgetId = WidgetId::of("menu.quit", 0);

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
struct BurstConfig {
    events_per_tick: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct BurstState {
    tick: u32,
    events_per_tick: u32,
    ui: UiState,
    activated: u32,
}

struct Burst;

impl Game for Burst {
    type Config = BurstConfig;
    type State = BurstState;
    const NAME: &'static str = "burst";
    const TICK_RATE: u32 = 60;

    fn init(config: &BurstConfig, _seed: u32) -> Result<BurstState, ConfigError> {
        Ok(BurstState {
            events_per_tick: config.events_per_tick,
            ..BurstState::default()
        })
    }

    fn tick(state: &mut BurstState, inputs: &Inputs, ctx: &mut TickCtx) {
        if let Some(game::widget::UiEvent::Activated(QUIT)) =
            ui_tick::<Burst>(state, inputs, ctx, |s| &mut s.ui)
        {
            state.activated += 1;
        }
        for i in 0..state.events_per_tick {
            ctx.emit("burst", state.tick, i as i32);
        }
        state.tick += 1;
    }

    fn hash(state: &BurstState, h: &mut StateHasher) {
        h.write_u32(state.tick);
        h.write_u32(state.events_per_tick);
        state.ui.hash_into(h);
        h.write_u32(state.activated);
    }

    fn draw(_state: &BurstState, _out: &mut DrawList) {}

    fn view(_state: &BurstState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }

    fn ui(state: &BurstState, ui: &mut UiTree) {
        ui.begin(&state.ui);
        ui.screen(MENU, Place::screen(Anchor::Center), |n| {
            n.column(|n| {
                n.button(PLAY, "Play");
                n.button(QUIT, "Quit");
            });
        });
    }
}

fn engine() -> Engine {
    Engine::new(Registry {
        entries: vec![
            entry::<Pong>(include_str!("../../pong/pong.json"), "Pong"),
            entry::<Burst>(r#"{"events_per_tick": 3}"#, "Burst"),
        ],
    })
}

fn exec(e: &mut Engine, json: &str) -> Response {
    let cmd = parse_command(json).unwrap_or_else(|err| panic!("{json}: {err}"));
    e.execute(cmd, &NoProgress)
        .unwrap_or_else(|err| panic!("{json}: {err}"))
}

fn open(e: &mut Engine, game: &str, sets: &[&str]) -> String {
    let cmd = serde_json::json!({
        "command": "open",
        "game": game,
        "seed": 1,
        "sets": sets,
    });
    let Response::Opened { session, .. } = exec(e, &cmd.to_string()) else {
        panic!("expected Opened");
    };
    session
}

#[test]
fn pong_step_caps_events_without_changing_hash_or_recording() {
    let mut e = engine();
    let full = open(&mut e, "pong", &[]);
    let null_cap = open(&mut e, "pong", &[]);
    let exact = open(&mut e, "pong", &[]);
    let above = open(&mut e, "pong", &[]);
    let capped = open(&mut e, "pong", &[]);
    let zero = open(&mut e, "pong", &[]);

    let step_json = |session: &str, extra: &str| {
        format!(
            r#"{{"command":"step","session":"{session}","ticks":600,"inputs":{{"players":[{{"axis":[0,1]}}]}}{extra}}}"#
        )
    };

    let full_resp = exec(&mut e, &step_json(&full, ""));
    let full_val = serde_json::to_value(&full_resp).unwrap();
    let Response::Stepped {
        tick: full_tick,
        hash: full_hash,
        events: full_events,
        events_omitted: full_omitted,
        ..
    } = full_resp
    else {
        panic!("expected Stepped");
    };
    assert_eq!(full_tick, 600);
    assert_eq!(full_events.len(), 4);
    assert_eq!(full_omitted, 0);
    assert!(full_val.get("events_omitted").is_none(), "{full_val}");

    for (session, extra) in [
        (&null_cap, r#","max_events":null"#),
        (&exact, r#","max_events":4"#),
        (&above, r#","max_events":10"#),
    ] {
        let resp = exec(&mut e, &step_json(session, extra));
        let val = serde_json::to_value(&resp).unwrap();
        assert_eq!(val, full_val, "{extra} should match uncapped answer");
        assert!(val.get("events_omitted").is_none(), "{val}");
    }

    let cap_resp = exec(&mut e, &step_json(&capped, r#","max_events":2"#));
    let cap_val = serde_json::to_value(&cap_resp).unwrap();
    let Response::Stepped {
        tick,
        hash,
        events,
        events_omitted,
        ..
    } = cap_resp
    else {
        panic!("expected Stepped");
    };
    assert_eq!((tick, hash.as_str()), (full_tick, full_hash.as_str()));
    assert_eq!(events, full_events[..2]);
    assert_eq!(events_omitted, 2);
    assert_eq!(cap_val["events_omitted"], 2);
    let recorded: Vec<_> = e.session(&capped).unwrap().record().events.concat();
    assert_eq!(
        recorded, full_events,
        "capped step still records every event in the replay"
    );

    let zero_resp = exec(&mut e, &step_json(&zero, r#","max_events":0"#));
    let zero_val = serde_json::to_value(&zero_resp).unwrap();
    let Response::Stepped {
        tick,
        hash,
        events,
        events_omitted,
        ..
    } = zero_resp
    else {
        panic!("expected Stepped");
    };
    assert_eq!((tick, hash.as_str()), (full_tick, full_hash.as_str()));
    assert!(events.is_empty());
    assert_eq!(events_omitted, 4);
    assert_eq!(zero_val["events_omitted"], 4);
    let recorded_zero: Vec<_> = e.session(&zero).unwrap().record().events.concat();
    assert_eq!(recorded_zero, full_events);
}

#[test]
fn multi_event_ticks_quiet_steps_and_navigate_all_honor_max_events() {
    let mut e = engine();

    // Single tick emitting 3 events capped at 2.
    let s1 = open(&mut e, "burst", &[]);
    let r = exec(
        &mut e,
        &format!(r#"{{"command":"step","session":"{s1}","ticks":1,"max_events":2}}"#),
    );
    let Response::Stepped {
        events,
        events_omitted,
        ..
    } = r
    else {
        panic!("expected Stepped");
    };
    assert_eq!(events.len(), 2);
    assert_eq!((events[0].value, events[1].value), (0, 1));
    assert_eq!(events_omitted, 1);

    // 5 ticks (15 events) capped at 4 keeps tick 0's 3 events plus tick 1's first event.
    let s2 = open(&mut e, "burst", &[]);
    let r = exec(
        &mut e,
        &format!(r#"{{"command":"step","session":"{s2}","ticks":5,"max_events":4}}"#),
    );
    let Response::Stepped {
        events,
        events_omitted,
        ..
    } = r
    else {
        panic!("expected Stepped");
    };
    assert_eq!(events.len(), 4);
    assert_eq!((events[2].id, events[2].value), (0, 2));
    assert_eq!((events[3].id, events[3].value), (1, 0));
    assert_eq!(events_omitted, 11);
    assert_eq!(e.session(&s2).unwrap().record().events.concat().len(), 15);

    // Quiet game or 0-tick step with max_events: 0 omits events_omitted.
    let quiet = open(&mut e, "burst", &["/events_per_tick=0"]);
    let quiet_val = serde_json::to_value(exec(
        &mut e,
        &format!(r#"{{"command":"step","session":"{quiet}","ticks":3,"max_events":0}}"#),
    ))
    .unwrap();
    assert_eq!(quiet_val["events"], serde_json::json!([]));
    assert!(quiet_val.get("events_omitted").is_none(), "{quiet_val}");

    let zero_ticks = serde_json::to_value(exec(
        &mut e,
        &format!(r#"{{"command":"step","session":"{s1}","ticks":0,"max_events":0}}"#),
    ))
    .unwrap();
    assert!(zero_ticks.get("events_omitted").is_none(), "{zero_ticks}");

    // Combined UI navigate sugar and max_events on one step.
    let s3 = open(&mut e, "burst", &[]);
    let nav = format!(
        r#"{{"command":"step","session":"{s3}","ticks":2,"inputs":[{{"players":[{{}}],"ui":{{"navigate":"down"}}}},{{"players":[{{}}],"ui":{{"activate":"menu.quit"}}}}],"max_events":1}}"#
    );
    let Response::Stepped {
        events,
        events_omitted,
        ..
    } = exec(&mut e, &nav)
    else {
        panic!("expected Stepped");
    };
    let recorded_nav = e.session(&s3).unwrap().record().events.concat();
    // 6 burst events across 2 ticks + 2 UI events (focus + activate) = 8 total; 1 kept, 7 omitted.
    assert_eq!(recorded_nav.len(), 8);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0], recorded_nav[0]);
    assert_eq!(events_omitted, 7);
    let Response::State { value, .. } = exec(
        &mut e,
        &format!(r#"{{"command":"state","session":"{s3}","pointer":"/activated"}}"#),
    ) else {
        panic!("expected State");
    };
    assert_eq!(value, serde_json::json!(1));
}

#[test]
fn invalid_max_events_is_rejected_and_null_stays_plain_step() {
    let uncapped = parse_command(r#"{"command":"step","session":"s1","ticks":1}"#).unwrap();
    assert!(matches!(uncapped, Command::Step { .. }));
    let null_cap =
        parse_command(r#"{"command":"step","session":"s1","ticks":1,"max_events":null}"#).unwrap();
    assert!(matches!(null_cap, Command::Step { .. }));

    for bad in ["-1", "1.5", "\"3\"", "true", "[]", "{}", "4294967296"] {
        let json = format!(r#"{{"command":"step","session":"s1","ticks":1,"max_events":{bad}}}"#);
        let err = parse_command(&json).unwrap_err();
        assert_eq!(err.code, ErrorCode::BadInputs, "{bad}: {err}");
        assert!(
            err.message.contains("max_events"),
            "error should name max_events for {bad}: {err}"
        );
    }

    let stepped = Response::Stepped {
        tick: 5,
        hash: "0123456789abcdef".into(),
        events: Vec::new(),
        ui_rejected: Vec::new(),
        events_omitted: 7,
    };
    let val = serde_json::to_value(&stepped).unwrap();
    assert_eq!(val["events_omitted"], 7);
    let back: Response = serde_json::from_value(val).unwrap();
    let Response::Stepped { events_omitted, .. } = back else {
        panic!("expected Stepped");
    };
    assert_eq!(events_omitted, 7);
}
