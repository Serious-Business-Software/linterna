//! E5 rule 14: the agent's `ui` command lays a portrait game out on 720 by 1280 (with or without an environment),
//! `DynSession::screen` reports the game's screen, and a landscape game still lays out on 1280 by 720.

use agent::{DynSession, Engine, NoProgress, Registry, Response, entry, parse_command};
use fixed::{Fx, WorldPos};
use game::session::Session;
use game::widget::{Anchor, Place, Size};
use game::{
    ConfigError, DrawList, Game, Inputs, Screen, StateHasher, TickCtx, UiTree, View, WidgetId,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, JsonSchema)]
struct NoConfig {}

const BAR: WidgetId = WidgetId::of("bar", 0);

fn corner(ui: &mut UiTree) {
    ui.screen(BAR, Place::screen(Anchor::BottomRight), |n| {
        n.spacer().width(Size::Px(100)).height(Size::Px(50));
    });
}

macro_rules! game {
    ($name:ident, $id:literal, $screen:expr) => {
        struct $name;
        impl Game for $name {
            type Config = NoConfig;
            type State = u32;
            const NAME: &'static str = $id;
            const TICK_RATE: u32 = 60;
            const SCREEN: Screen = $screen;
            fn init(_: &NoConfig, _: u32) -> Result<u32, ConfigError> {
                Ok(0)
            }
            fn tick(_: &mut u32, _: &Inputs, _: &mut TickCtx) {}
            fn hash(state: &u32, h: &mut StateHasher) {
                h.write_u32(*state);
            }
            fn draw(_: &u32, _: &mut DrawList) {}
            fn view(_: &u32) -> View {
                View {
                    center: WorldPos::default(),
                    half_height: Fx::ONE,
                }
            }
            fn ui(_: &u32, ui: &mut UiTree) {
                corner(ui);
            }
        }
    };
}

game!(Upright, "upright", Screen::PORTRAIT);
game!(Wide, "wide", Screen::LANDSCAPE);

fn widgets(game: &str, env: &str) -> String {
    let registry = Registry {
        entries: vec![
            entry::<Upright>("{}", "portrait"),
            entry::<Wide>("{}", "landscape"),
        ],
    };
    let mut e = Engine::new(registry);
    let open = format!(r#"{{"command": "open", "game": "{game}", "seed": 1}}"#);
    e.execute(parse_command(&open).unwrap(), &NoProgress)
        .unwrap();
    let ui = format!(r#"{{"command": "ui", "session": "s1"{env}}}"#);
    match e.execute(parse_command(&ui).unwrap(), &NoProgress).unwrap() {
        Response::Ui { widgets, .. } => widgets,
        other => panic!("not a ui answer: {other:?}"),
    }
}

#[test]
fn a_portrait_game_lays_out_on_its_screen() {
    let listed = widgets("upright", "");
    assert!(
        listed.lines().next().unwrap().contains(" 620,1230 100x50"),
        "{listed}"
    );
    let listed = widgets("upright", r#", "env": {"text_scale": 125}"#);
    assert!(
        listed.lines().next().unwrap().contains(" 620,1230 100x50"),
        "{listed}"
    );
    let listed = widgets("wide", "");
    assert!(
        listed.lines().next().unwrap().contains(" 1180,670 100x50"),
        "{listed}"
    );
}

#[test]
fn sessions_report_their_screen() {
    let upright = Session::<Upright>::new(NoConfig {}, 1, 60).unwrap();
    assert_eq!(DynSession::screen(&upright), Screen::PORTRAIT);
    let wide = Session::<Wide>::new(NoConfig {}, 1, 60).unwrap();
    assert_eq!(DynSession::screen(&wide), Screen::LANDSCAPE);
}
