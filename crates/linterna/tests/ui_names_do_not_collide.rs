//! Part of conformance test 40 of the UI toolkit contract: the prelude's new UI names sit beside the existing
//! prelude, the render names, the text module and the older immediate UI without a clash, so a game can
//! glob-import them all and declare a menu. Only some globs supply names used here; the others are imported so that
//! any of their names that matched a new prelude name would make its use ambiguous.

#![allow(unused_imports)]

use linterna::game::render::*;
use linterna::game::text::*;
use linterna::game::ui::*;
use linterna::prelude::*;

#[derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
struct NoConfig {}

#[derive(Clone, Default, serde::Serialize)]
struct Menu {
    ui: UiState,
    started: bool,
}

const START: WidgetId = WidgetId::of("menu.start", 0);

struct Tiny;

impl Game for Tiny {
    type Config = NoConfig;
    type State = Menu;
    const NAME: &'static str = "tiny";
    const TICK_RATE: u32 = 30;

    fn init(_config: &NoConfig, _seed: u32) -> Result<Menu, ConfigError> {
        Ok(Menu::default())
    }
    fn tick(state: &mut Menu, inputs: &Inputs, ctx: &mut TickCtx) {
        let event: Option<UiEvent> = ui_tick::<Tiny>(state, inputs, ctx, |s| &mut s.ui);
        if let Some(UiEvent::Activated(START)) = event {
            state.started = true;
        }
    }
    fn hash(state: &Menu, h: &mut StateHasher) {
        state.ui.hash_into(h);
        h.write_u32(u32::from(state.started));
    }
    fn draw(_state: &Menu, _out: &mut DrawList) {}
    fn view(_state: &Menu) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(5),
        }
    }
    fn render(_state: &Menu, plan: &mut RenderPlan) {
        plan.post(PostStage::Final, PostPass::Pixelate { cell: 1 });
    }
    fn ui(state: &Menu, ui: &mut UiTree) {
        ui.begin(&state.ui);
        ui.screen(
            WidgetId::of("menu", 0),
            Place::screen(Anchor::Center),
            |n| {
                n.column(|n| {
                    let who = linterna::game::widget::Arg::Int(1);
                    n.label(t_args("menu.players", vec![("count", who)]));
                    n.button(START, t("menu.start")).width(Size::Px(160));
                });
            },
        );
        ui.capture_navigation(true);
    }
}

#[test]
fn a_game_glob_importing_everything_declares_and_takes_a_menu() {
    let mut session = Session::<Tiny>::new(NoConfig {}, 1, 8).unwrap();
    let inputs = Inputs {
        ui: Some(UiAction::Activate(START)),
        ..Inputs::default()
    };
    session.step(&inputs);
    assert!(session.state().started);
    assert_eq!(session.state().ui.focus(), Some(START));
    let _: Option<&linterna::ui::WidgetId> = None;
}
