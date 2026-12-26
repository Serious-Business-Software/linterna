//! A speed test drawn offscreen: every section is timed, and measuring changes nothing in the game.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::session::Session;
use game::{Color, ConfigError, DrawItem, DrawList, Game, Inputs, StateHasher, TickCtx, View};
use runtime::speed_test::SpeedTest;
use runtime::speed_test::headless::run;

struct Two;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct Ticks(u32);

const EACH: u32 = 30;

impl Game for Two {
    const NAME: &'static str = "two";
    const TICK_RATE: u32 = 60;
    type Config = ();
    type State = Ticks;

    fn init(_: &(), _: u32) -> Result<Ticks, ConfigError> {
        Ok(Ticks(0))
    }

    fn tick(state: &mut Ticks, _: &Inputs, ctx: &mut TickCtx) {
        match state.0 {
            t if t == 2 * EACH => ctx.speed_done(),
            t if t % EACH == 0 && t < 2 * EACH => ctx.speed_section(t / EACH),
            _ => {}
        }
        state.0 += 1;
    }

    fn hash(state: &Ticks, h: &mut StateHasher) {
        h.write_u32(state.0);
    }

    fn draw(_: &Ticks, out: &mut DrawList) {
        out.push(
            1,
            false,
            DrawItem::Rect {
                center: WorldPos::default(),
                half: Vec2Fx::new(Fx::ONE, Fx::ONE),
                color: Color::White,
            },
        );
    }

    fn view(_: &Ticks) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(9),
        }
    }
}

#[test]
fn every_section_is_timed_and_the_game_is_the_same() {
    let session = || Session::<Two>::from_json(serde_json::json!(null), 1, 60).expect("a session");
    let (mut measured, mut plain) = (session(), session());
    let test = SpeedTest {
        sections: &["first", "second"],
        file: None,
    };
    let report = run::<Two>(&mut measured, test, [320, 180], 1, 1_000).expect("it draws");
    assert!(report.finished);
    let names: Vec<&str> = report.sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["first", "second"]);
    assert!(report.sections.iter().all(|s| s.frames == 20), "{report:?}");
    assert_eq!(report.device.pixels, [320, 180]);
    assert_eq!(measured.tick_index(), 2 * EACH + 1);
    for _ in 0..measured.tick_index() {
        plain.step(&Inputs::default());
    }
    assert_eq!(measured.hash(), plain.hash());
}
