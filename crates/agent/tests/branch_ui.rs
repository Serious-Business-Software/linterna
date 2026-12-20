//! RB contract tests 5 (UI part) and 6 (events part): a branch lists only the replacement UI actions it drops, on
//! both paths, and the base reports a recording whose events no longer match.

use agent::branch::{BranchSpec, Divergence, run};
use agent::{GameEntry, NoProgress, StepInputs, UiRejected, entry};
use fixed::{Fx, WorldPos};
use game::replay::GameReplay;
use game::session::Session;
use game::widget::{Anchor, Place, ui_tick};
use game::{
    ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, UiAction, UiState, UiTree, View,
    WidgetId,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, JsonSchema)]
struct PanelConfig {
    load: bool,
}

const PANEL: WidgetId = WidgetId::of("panel", 0);
const LOAD: WidgetId = WidgetId::of("panel.load", 0);
const OFF: WidgetId = WidgetId::of("panel.off", 0);

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct PanelState {
    ui: UiState,
    load: bool,
    loads: u32,
}

/// Two buttons: Load, enabled by the config, and Off, never enabled. Activating Load counts and emits `load`.
struct Panel;

impl Game for Panel {
    type Config = PanelConfig;
    type State = PanelState;
    const NAME: &'static str = "panel";
    const TICK_RATE: u32 = 60;
    fn init(config: &PanelConfig, _seed: u32) -> Result<PanelState, ConfigError> {
        Ok(PanelState {
            load: config.load,
            ..PanelState::default()
        })
    }
    fn tick(state: &mut PanelState, inputs: &Inputs, ctx: &mut TickCtx) {
        if let Some(game::widget::UiEvent::Activated(LOAD)) =
            ui_tick::<Panel>(state, inputs, ctx, |s| &mut s.ui)
        {
            state.loads += 1;
            ctx.emit("load", 0, 1);
        }
    }
    fn hash(state: &PanelState, h: &mut StateHasher) {
        state.ui.hash_into(h);
        h.write_u32(u32::from(state.load));
        h.write_u32(state.loads);
    }
    fn draw(_state: &PanelState, _out: &mut DrawList) {}
    fn view(_state: &PanelState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
    fn ui(state: &PanelState, ui: &mut UiTree) {
        ui.begin(&state.ui);
        ui.screen(PANEL, Place::screen(Anchor::Center), |n| {
            n.column(|n| {
                n.button(LOAD, "Load").enabled(state.load);
                n.button(OFF, "Off").enabled(false);
            });
        });
    }
}

fn panel() -> GameEntry {
    entry::<Panel>(r#"{"load": true}"#, "Panel")
}

fn press(id: WidgetId) -> Inputs {
    Inputs {
        ui: Some(UiAction::Activate(id)),
        ..Inputs::default()
    }
}

/// Sixty ticks with Load activated at tick 5 (accepted, so recorded).
fn recorded() -> GameReplay {
    let mut s = Session::<Panel>::from_json(serde_json::json!({"load": true}), 1, 60).unwrap();
    for t in 0..60 {
        s.step(&if t == 5 {
            press(LOAD)
        } else {
            Inputs::default()
        });
    }
    assert_eq!(s.state().loads, 1);
    s.record()
}

#[test]
fn only_replacement_actions_the_branch_drops_are_listed_on_both_paths() {
    let replay = recorded();
    let window = BranchSpec {
        at: 10,
        inputs: Some(StepInputs::PerTick(vec![press(OFF), Inputs::default()])),
        ..BranchSpec::default()
    };
    let disabled = vec![UiRejected {
        tick: 10,
        reason: "disabled".into(),
    }];
    let shared = run(&panel(), &replay, &window, &NoProgress).unwrap().0;
    assert_eq!(shared.ui_rejected, disabled);
    let changed = BranchSpec {
        sets: vec!["/load=false".into()],
        ..window.clone()
    };
    let (two, kept) = run(&panel(), &replay, &changed, &NoProgress).unwrap();
    assert_eq!(
        two.ui_rejected, disabled,
        "the recorded Load at tick 5, dropped by the branch, is not listed"
    );
    assert_eq!(kept.state_json().unwrap()["loads"], 0);
    let json = serde_json::to_value(&two).unwrap();
    assert_eq!(
        json["ui_rejected"],
        serde_json::json!([{"tick": 10, "reason": "disabled"}])
    );
}

#[test]
fn the_base_reports_recorded_events_it_no_longer_emits() {
    let mut replay = recorded();
    replay.events[5].clear();
    let r = run(&panel(), &replay, &BranchSpec::default(), &NoProgress)
        .unwrap()
        .0;
    let events = Divergence {
        tick: 6,
        what: "events".into(),
    };
    assert_eq!(r.base_diverged, Some(events));
    assert_eq!(r.first_divergence, None);
    let json = serde_json::to_value(&r).unwrap();
    assert!(json.get("ui_rejected").is_none(), "{json}");
}
