//! The agent's `ui` command lists a session's widgets for the default host and for an environment it names, and
//! `step` answers list the UI actions the session dropped, with the tick and the reason.

use agent::{
    Command, Engine, ErrorCode, NoProgress, Registry, Response, StepInputs, UiRejected, entry,
    parse_command,
};
use fixed::{Fx, WorldPos};
use game::widget::{Anchor, Place};
use game::{
    ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, UiAction, UiTree, View, WidgetId,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, JsonSchema)]
struct NoConfig {}

const MENU: WidgetId = WidgetId::of("menu", 0);
const PLAY: WidgetId = WidgetId::of("menu.play", 0);
const LOAD: WidgetId = WidgetId::of("menu.load", 0);

/// A title menu: Play counts presses, Load is disabled, and after two presses the menu closes.
struct Menu;

impl Game for Menu {
    type Config = NoConfig;
    type State = u32;
    const NAME: &'static str = "menu";
    const TICK_RATE: u32 = 60;
    fn init(_config: &NoConfig, _seed: u32) -> Result<u32, ConfigError> {
        Ok(0)
    }
    fn tick(state: &mut u32, inputs: &Inputs, _ctx: &mut TickCtx) {
        *state += u32::from(inputs.ui == Some(UiAction::Activate(PLAY)));
    }
    fn hash(state: &u32, h: &mut StateHasher) {
        h.write_u32(*state);
    }
    fn draw(_state: &u32, _out: &mut DrawList) {}
    fn view(_state: &u32) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
    fn ui(state: &u32, ui: &mut UiTree) {
        if *state < 2 {
            ui.screen(MENU, Place::safe(Anchor::Center), |n| {
                n.label("Menu");
                n.button(PLAY, "Play");
                n.button(LOAD, "Load").enabled(false);
                n.button(WidgetId::of("menu.quit", 0), game::widget::t("menu.quit"));
            });
        }
    }
}

fn engine() -> Engine {
    let registry = Registry {
        entries: vec![entry::<Menu>("{}", "a title menu")],
    };
    let mut e = Engine::new(registry);
    let open = parse_command(r#"{"command": "open", "game": "menu", "seed": 1}"#).unwrap();
    e.execute(open, &NoProgress).unwrap();
    e
}

fn run(e: &mut Engine, json: &str) -> Response {
    let command = parse_command(json).unwrap_or_else(|err| panic!("{json}: {err}"));
    e.execute(command, &NoProgress)
        .unwrap_or_else(|err| panic!("{json}: {err}"))
}

fn listed(r: Response) -> (u32, String, Vec<String>) {
    let Response::Ui {
        tick,
        widgets,
        warnings,
    } = r
    else {
        panic!("not a ui answer: {r:?}")
    };
    (tick, widgets, warnings)
}

fn step(e: &mut Engine, ticks: u32, ui: Option<UiAction>) -> Response {
    let inputs = Inputs {
        ui,
        ..Inputs::default()
    };
    let command = Command::Step {
        session: "s1".into(),
        ticks,
        inputs: StepInputs::Hold(inputs),
    };
    e.execute(command, &NoProgress).unwrap()
}

#[test]
fn the_ui_command_lists_the_widgets_for_the_default_host() {
    let mut e = engine();
    let (tick, widgets, warnings) = listed(run(&mut e, r#"{"command": "ui", "session": "s1"}"#));
    assert_eq!(tick, 0);
    let lines: Vec<&str> = widgets.lines().collect();
    assert_eq!(lines.len(), 5, "{widgets}");
    assert!(
        lines[0].starts_with(&format!("screen #{:08x} ", MENU.0)),
        "{widgets}"
    );
    assert!(lines[1].starts_with("  label ") && lines[1].ends_with(" \"Menu\""));
    assert!(lines[2].starts_with(&format!("  button #{:08x} ", PLAY.0)));
    assert!(lines[2].ends_with(" \"Play\""), "{widgets}");
    assert!(lines[3].ends_with(" \"Load\" disabled"), "{widgets}");
    assert!(lines[4].ends_with(" \"[missing: menu.quit]\""), "{widgets}");
    assert_eq!(warnings, vec![r#"MissingKey("menu.quit")"#.to_string()]);
}

#[test]
fn an_environment_changes_the_layout_and_a_bad_one_is_refused() {
    let mut e = engine();
    let (_, plain, _) = listed(run(&mut e, r#"{"command": "ui", "session": "s1"}"#));
    let env = r#"{"command": "ui", "session": "s1", "env": {"text_scale": 200, "contrast": "high", "locale": "en", "safe_area": [40, 0, 0, 0], "last_input": "controller"}}"#;
    let (_, large, _) = listed(run(&mut e, env));
    assert_eq!(large.lines().count(), plain.lines().count());
    assert_ne!(large, plain);
    let size = |text: &str| -> Vec<String> {
        text.lines()
            .map(|l| {
                l.split(' ')
                    .find(|w| w.contains('x'))
                    .unwrap_or("")
                    .to_string()
            })
            .collect()
    };
    assert_ne!(size(&large), size(&plain), "{large}\n{plain}");
    for bad in [
        r#"{"command": "ui", "session": "s1", "env": {"text_scale": 110}}"#,
        r#"{"command": "ui", "session": "s1", "env": {"locale": "not a tag"}}"#,
    ] {
        let err = e
            .execute(parse_command(bad).unwrap(), &NoProgress)
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::BadInputs, "{bad}");
    }
    let unknown = r#"{"command": "ui", "session": "s1", "env": {"zoom": 2}}"#;
    assert_eq!(
        parse_command(unknown).unwrap_err().code,
        ErrorCode::BadInputs
    );
    let missing = parse_command(r#"{"command": "ui", "session": "s9"}"#).unwrap();
    let err = e.execute(missing, &NoProgress).unwrap_err();
    assert_eq!(err.code, ErrorCode::UnknownSession);
}

#[test]
fn step_answers_list_the_dropped_actions() {
    let mut e = engine();
    let Response::Stepped { ui_rejected, .. } = step(&mut e, 1, Some(UiAction::Activate(PLAY)))
    else {
        panic!("not a step answer")
    };
    assert_eq!(ui_rejected, vec![]);
    let Response::Stepped {
        tick, ui_rejected, ..
    } = step(&mut e, 2, Some(UiAction::Activate(LOAD)))
    else {
        panic!("not a step answer")
    };
    assert_eq!(tick, 3);
    let disabled = |tick| UiRejected {
        tick,
        reason: "disabled".into(),
    };
    assert_eq!(ui_rejected, vec![disabled(1), disabled(2)]);
    step(&mut e, 1, Some(UiAction::Activate(PLAY)));
    let Response::Stepped { ui_rejected, .. } = step(&mut e, 1, Some(UiAction::Focus(MENU))) else {
        panic!("not a step answer")
    };
    let none = UiRejected {
        tick: 4,
        reason: "no_tree".into(),
    };
    assert_eq!(ui_rejected, vec![none]);
    let (_, widgets, _) = listed(run(&mut e, r#"{"command": "ui", "session": "s1"}"#));
    assert_eq!(widgets, "");
}

#[test]
fn ui_rejected_is_omitted_from_json_when_nothing_was_dropped() {
    let mut e = engine();
    let quiet = serde_json::to_value(step(&mut e, 1, None)).unwrap();
    assert!(quiet.get("ui_rejected").is_none(), "{quiet}");
    let loud = serde_json::to_value(step(&mut e, 1, Some(UiAction::Activate(LOAD)))).unwrap();
    assert_eq!(
        loud["ui_rejected"],
        serde_json::json!([{"tick": 1, "reason": "disabled"}])
    );
}
