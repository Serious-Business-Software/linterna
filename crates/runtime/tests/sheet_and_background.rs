//! When the app goes to the background with a sheet up, the tick that tells the game so holds nothing else.

use game::purchases::Product;
use game::{
    ConfigError, DrawList, Fx, Game, Inputs, Signal, StateHasher, TickCtx, View, WorldPos, buttons,
};
use runtime::launch::{LiveSession, MemoryProfile, ScriptedClock};
use runtime::runner_ui::RunnerUi;
use services::{Service, ServiceHost, Sheet};

struct Quiet;

impl Game for Quiet {
    type Config = u32;
    type State = u32;
    const NAME: &'static str = "quiet";
    const TICK_RATE: u32 = 10;
    fn init(_: &u32, _: u32) -> Result<u32, ConfigError> {
        Ok(0)
    }
    fn tick(_: &mut u32, _: &Inputs, _: &mut TickCtx) {}
    fn hash(_: &u32, _: &mut StateHasher) {}
    fn draw(_: &u32, _: &mut DrawList) {}
    fn view(_: &u32) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(9),
        }
    }
    fn products() -> &'static [Product] {
        &[]
    }
}

/// Always asks the player something.
struct Asking;

impl Service for Asking {
    fn name(&self) -> &'static str {
        "asking"
    }
    fn handle(&mut self, _: &game::Event, _: u64) {}
    fn poll(&mut self, _: u64) -> Option<Signal> {
        None
    }
    fn sheet(&self) -> Option<Sheet> {
        Some(Sheet {
            title: "Well?".into(),
            lines: vec![],
            choices: vec!["Yes".into()],
        })
    }
}

fn leaving() -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].axis = [1, 0];
    inputs.players[0].buttons = buttons::ACTION | buttons::BACKGROUNDED;
    inputs
}

#[test]
fn only_the_news_that_the_app_left_gets_past_a_sheet() {
    let theme = ui::Host::new(ui::Theme::default(), None, ui::UiEnv::headless(), 10);
    let mut runner = RunnerUi::new(theme, [1280, 720]);
    let mut inputs = leaving();
    runner.withhold(&mut inputs);
    assert_eq!(inputs, leaving(), "without a sheet it all does");

    let mut live = LiveSession::<Quiet, MemoryProfile, ScriptedClock>::live(0.into(), 1, None, 4);
    let live = live.as_mut().unwrap();
    let mut host = ServiceHost::new();
    host.add(Box::new(Asking));
    live.set_services(Some(host));
    runner.tick_live(live, &mut Inputs::default());
    runner.withhold(&mut inputs);
    let mut left = Inputs::default();
    left.players[0].buttons = buttons::BACKGROUNDED;
    assert_eq!(inputs, left);
}
