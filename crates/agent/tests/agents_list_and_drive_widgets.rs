//! Conformance test 38 of the UI toolkit contract: an agent lists a menu's widgets, drives it with recorded actions,
//! widgets named by key and `navigate`, sees dropped actions in `ui_rejected`, and saves a replay that verifies.
//! The sugar is resolved before stepping and never recorded: the replay holds the plain actions.

use agent::{Engine, ErrorCode, NoProgress, Registry, Response, UiRejected, entry, parse_command};
use fixed::{Fx, WorldPos};
use game::widget::{Anchor, Place, ui_tick};
use game::{
    ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, UiState, UiTree, View, WidgetId,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, JsonSchema)]
struct NoConfig {}

const MENU: WidgetId = WidgetId::of("menu", 0);
const PLAY: WidgetId = WidgetId::of("menu.play", 0);
const LOAD: WidgetId = WidgetId::of("menu.load", 0);
const QUIT: WidgetId = WidgetId::of("menu.quit", 0);

fn slot(n: u32) -> WidgetId {
    WidgetId::of("bag.slot", n)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct MenuState {
    ui: UiState,
    played: u32,
    quit: u32,
}

/// A column of three buttons, with Load disabled, and a bag of four slots below it.
struct Menu;

impl Game for Menu {
    type Config = NoConfig;
    type State = MenuState;
    const NAME: &'static str = "menu";
    const TICK_RATE: u32 = 60;
    fn init(_config: &NoConfig, _seed: u32) -> Result<MenuState, ConfigError> {
        Ok(MenuState::default())
    }
    fn tick(state: &mut MenuState, inputs: &Inputs, ctx: &mut TickCtx) {
        if let Some(event) = ui_tick::<Menu>(state, inputs, ctx, |s| &mut s.ui) {
            match event {
                game::widget::UiEvent::Activated(PLAY) => state.played += 1,
                game::widget::UiEvent::Activated(QUIT) => state.quit += 1,
                _ => {}
            }
        }
    }
    fn hash(state: &MenuState, h: &mut StateHasher) {
        state.ui.hash_into(h);
        h.write_u32(state.played);
        h.write_u32(state.quit);
    }
    fn draw(_state: &MenuState, _out: &mut DrawList) {}
    fn view(_state: &MenuState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
    fn ui(state: &MenuState, ui: &mut UiTree) {
        ui.begin(&state.ui);
        ui.screen(MENU, Place::screen(Anchor::Center), |n| {
            n.column(|n| {
                n.button(PLAY, "Play");
                n.button(LOAD, "Load").enabled(false);
                n.button(QUIT, "Quit");
                n.grid(4, |n| {
                    for i in 0..4 {
                        n.slot(slot(i), None, 0);
                    }
                });
            });
        });
    }
}

fn engine() -> Engine {
    let registry = Registry {
        entries: vec![entry::<Menu>("{}", "a menu")],
    };
    let mut e = Engine::new(registry);
    run(&mut e, r#"{"command": "open", "game": "menu", "seed": 1}"#);
    e
}

fn run(e: &mut Engine, json: &str) -> Response {
    let command = parse_command(json).unwrap_or_else(|err| panic!("{json}: {err}"));
    e.execute(command, &NoProgress)
        .unwrap_or_else(|err| panic!("{json}: {err}"))
}

/// One tick with player one idle and `ui` as the inputs' UI action.
fn step(e: &mut Engine, ui: &str) -> Vec<UiRejected> {
    let inputs = format!(r#"{{"players": [{{}}], "ui": {ui}}}"#);
    let json = format!(r#"{{"command": "step", "session": "s1", "ticks": 1, "inputs": {inputs}}}"#);
    let Response::Stepped { ui_rejected, .. } = run(e, &json) else {
        panic!("not a step answer")
    };
    ui_rejected
}

fn state(e: &mut Engine) -> serde_json::Value {
    let Response::State { value, .. } = run(e, r#"{"command": "state", "session": "s1"}"#) else {
        panic!("not a state answer")
    };
    value
}

fn focused(e: &mut Engine) -> String {
    let Response::Ui { widgets, .. } = run(e, r#"{"command": "ui", "session": "s1"}"#) else {
        panic!("not a ui answer")
    };
    let line = widgets.lines().find(|l| l.ends_with(" focused"));
    line.unwrap_or("").trim().to_string()
}

#[test]
fn agents_list_and_drive_widgets() {
    let mut e = engine();
    let Response::Ui { widgets, .. } = run(&mut e, r#"{"command": "ui", "session": "s1"}"#) else {
        panic!("not a ui answer")
    };
    assert_eq!(widgets.lines().count(), 10, "{widgets}");
    assert!(focused(&mut e).is_empty());
    // A recorded form, then the same widget named by key.
    let play = PLAY.0;
    assert!(step(&mut e, &format!(r#"{{"activate": {play}}}"#)).is_empty());
    assert!(step(&mut e, r#"{"activate": "menu.play"}"#).is_empty());
    assert_eq!(state(&mut e)["played"], 2);
    // Navigation from the focused Play skips the disabled Load.
    assert!(focused(&mut e).starts_with(&format!("button #{play:08x}")));
    assert!(step(&mut e, r#"{"navigate": "down"}"#).is_empty());
    let quit = focused(&mut e);
    assert!(
        quit.starts_with(&format!("button #{:08x}", QUIT.0)),
        "{quit}"
    );
    assert!(step(&mut e, r#"{"activate": "menu.quit"}"#).is_empty());
    assert_eq!(state(&mut e)["quit"], 1);
    // A disabled widget and an unknown one are dropped and reported.
    let dropped = step(&mut e, r#"{"activate": "menu.load"}"#);
    let disabled = UiRejected {
        tick: 4,
        reason: "disabled".into(),
    };
    assert_eq!(dropped, vec![disabled]);
    assert_eq!(
        step(&mut e, r#"{"focus": "bag.slot#9"}"#)[0].reason,
        "unknown"
    );
    // A per-tick list mixing the forms: a slot named with its index, a navigation, nothing.
    let list = r#"[{"players": [{}], "ui": {"focus": "bag.slot#2"}}, {"players": [{}], "ui": {"navigate": "right"}}, {"players": [{}]}]"#;
    let json = format!(r#"{{"command": "step", "session": "s1", "ticks": 3, "inputs": {list}}}"#);
    let Response::Stepped { tick, .. } = run(&mut e, &json) else {
        panic!("not a step answer")
    };
    assert_eq!(tick, 9);
    let held = focused(&mut e);
    assert!(
        held.starts_with(&format!("slot #{:08x}", slot(3).0)),
        "{held}"
    );
    // The replay holds plain actions and verifies.
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("agents_drive_widgets");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("menu.json");
    let _ = std::fs::remove_file(&path);
    let save = format!(
        r#"{{"command": "save", "session": "s1", "path": {:?}}}"#,
        path.display().to_string()
    );
    run(&mut e, &save);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("navigate") && !text.contains("menu.play"));
    assert!(text.contains(&format!("\"activate\": {play}")), "{text}");
    let verify = format!(
        r#"{{"command": "verify", "path": {:?}}}"#,
        path.display().to_string()
    );
    let Response::Verified { ok, .. } = run(&mut e, &verify) else {
        panic!("not a verify answer")
    };
    assert!(ok);
}

#[test]
fn bad_sugar_is_refused_before_stepping() {
    let mut e = engine();
    for (inputs, valid) in [
        (r#"{"ui": {"navigate": "sideways"}}"#, 4),
        (r#"{"ui": {"activate": "bag.slot#x"}}"#, 0),
        (
            r#"{"ui": {"activate": "menu.play", "focus": "menu.quit"}}"#,
            0,
        ),
    ] {
        let json =
            format!(r#"{{"command": "step", "session": "s1", "ticks": 1, "inputs": {inputs}}}"#);
        let err = parse_command(&json).unwrap_err();
        assert_eq!(err.code, ErrorCode::BadInputs, "{inputs}");
        assert_eq!(err.valid.len(), valid, "{inputs}: {err}");
    }
    let Response::Tick { tick, .. } = run(&mut e, r#"{"command": "hash", "session": "s1"}"#) else {
        panic!("not a hash answer")
    };
    assert_eq!(tick, 0);
}

#[test]
fn a_held_navigation_moves_once_a_tick() {
    let mut e = engine();
    step(&mut e, r#"{"focus": "menu.play"}"#);
    let json = r#"{"command": "step", "session": "s1", "ticks": 2, "inputs": {"players": [{}], "ui": {"navigate": "down"}}}"#;
    run(&mut e, json);
    let at = focused(&mut e);
    assert!(at.starts_with(&format!("slot #{:08x}", slot(0).0)), "{at}");
}
