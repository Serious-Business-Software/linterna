//! A game written with the prelude alone, as a game crate for a handheld is.

use handheld::prelude::*;
use handheld::pretend::Pretend;

/// Turns the crank into a number on the screen.
struct Dial;

impl Game for Dial {
    type Config = ();
    type State = (Notches, i32);
    const NAME: &'static str = "dial";
    const TICK_RATE: u32 = 30;
    const CRANK: bool = true;
    const SCREEN: Screen = Screen {
        size: [400, 240],
        ..Screen::LANDSCAPE
    };
    const ONE_BIT: Option<OneBit> = Some(OneBit::PATTERN);
    fn init(_: &(), _: u32) -> Result<Self::State, ConfigError> {
        Ok((Notches::new(12), 0))
    }
    fn tick(state: &mut Self::State, inputs: &Inputs, _: &mut TickCtx) {
        state.1 += state.0.step(inputs.crank);
    }
    fn hash(state: &Self::State, h: &mut StateHasher) {
        state.0.hash(h);
        h.write(&state.1);
    }
    fn draw(state: &Self::State, out: &mut DrawList) {
        let text = DrawItem::Text {
            pos: WorldPos::from_units(Fx::from_int(200), Fx::from_int(100)),
            text: state.1.to_string(),
            font: FontId::DEFAULT,
            px: 24,
            color: Color::Black,
            align: Align::Center,
            max_width: None,
            layer: 0,
        };
        out.push_in(Space::Screen, 1, false, text);
    }
}

#[test]
fn it_is_a_game_on_a_device() {
    let mut runner: Runner<Dial> = Runner::new((), 1).unwrap();
    assert_eq!(runner.refresh_rate(), 30);
    let mut device = Pretend::default();
    for angle in [0, 9_000, 18_000] {
        let docked = false;
        device.crank = Some(handheld::CrankReading { angle, docked });
        assert!(runner.frame(&mut device));
        device.clock += 33_333;
    }
    assert_eq!(runner.session().state().1, 6);
    assert_eq!(runner.picture().size(), [400, 240]);
    assert!(device.log.is_empty(), "{:?}", device.log);
}
