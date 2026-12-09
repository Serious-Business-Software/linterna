//! The agent's type-erased sessions expose the game's widget tree and the last step's UI rejection.

use agent::DynSession;
use fixed::{Fx, WorldPos};
use game::session::Session;
use game::widget::{Anchor, Place, Rejection};
use game::{
    ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, UiAction, UiTree, View, WidgetId,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, JsonSchema)]
struct NoConfig {}

const PLAY: WidgetId = WidgetId::of("menu.play", 0);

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
            ui.screen(
                WidgetId::of("menu", 0),
                Place::screen(Anchor::Center),
                |n| {
                    n.button(PLAY, "Play");
                },
            );
        }
    }
}

#[test]
fn a_dyn_session_lists_widgets_and_reports_rejections() {
    let mut s: Box<dyn DynSession> = Box::new(Session::<Menu>::new(NoConfig {}, 1, 1).unwrap());
    assert!(s.ui_tree().get(PLAY).is_some());
    assert_eq!(s.ui_rejection(), None);
    let play = Inputs {
        ui: Some(UiAction::Activate(PLAY)),
        ..Inputs::default()
    };
    s.step(&play);
    assert_eq!(s.ui_rejection(), None);
    s.step(&Inputs {
        ui: Some(UiAction::Focus(WidgetId::of("menu", 0))),
        ..Inputs::default()
    });
    assert_eq!(s.ui_rejection(), Some(Rejection::WrongRole));
    s.step(&play);
    assert!(s.ui_tree().is_empty());
    s.step(&play);
    assert_eq!(s.ui_rejection(), Some(Rejection::NoTree));
    assert_eq!(s.fork().ui_rejection(), Some(Rejection::NoTree));
}
