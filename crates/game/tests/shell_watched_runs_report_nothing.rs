//! Watching a run again in `Shell` reports no achievement and no score: they were reported when it was played.

use game::progress::Report;
use game::session::Session;
use game::{
    ConfigError, DrawList, Game, Inputs, RunEnd, Shell, ShellPhase, StateHasher, TickCtx, View,
    buttons,
};

/// Reports in every way a game can on the tick Action is pressed, which also ends the run.
struct Reporter;

impl Game for Reporter {
    type Config = ();
    type State = bool;
    const NAME: &'static str = "reporter";
    const TICK_RATE: u32 = 60;

    fn init(_: &(), _: u32) -> Result<bool, ConfigError> {
        Ok(false)
    }

    fn tick(over: &mut bool, inputs: &Inputs, ctx: &mut TickCtx) {
        if inputs.players[0].buttons & buttons::ACTION != 0 {
            ctx.unlock(0);
            ctx.progress(1, 5);
            ctx.add_progress(2, 1);
            ctx.submit_score(0, 90);
            ctx.emit("cheer", 0, 0);
            *over = true;
        }
    }

    fn hash(over: &bool, h: &mut StateHasher) {
        h.write_u32(u32::from(*over));
    }

    fn draw(_: &bool, _: &mut DrawList) {}

    fn view(_: &bool) -> View {
        View {
            center: fixed::WorldPos::default(),
            half_height: fixed::Fx::from_int(9),
        }
    }

    fn run_end(over: &bool) -> Option<RunEnd> {
        over.then(|| RunEnd {
            title: "Over".into(),
            details: vec![],
        })
    }
}

type Run = Session<Shell<Reporter>>;

/// Holds `held` for a tick and lets go for another; returns how many reports and cheers came out.
fn press(run: &mut Run, held: u16) -> (usize, usize) {
    let mut inputs = Inputs::default();
    inputs.players[0].buttons = held;
    let mut seen = (0, 0);
    for inputs in [inputs, Inputs::default()] {
        run.step(&inputs);
        for event in run.events() {
            seen.0 += usize::from(Report::from_event(event).is_some());
            seen.1 += usize::from(event.kind == "cheer");
        }
    }
    seen
}

#[test]
fn a_run_reports_when_it_is_played_and_not_when_it_is_watched() {
    let mut run = Run::new((), 7, 1).unwrap();
    press(&mut run, buttons::START);
    assert_eq!(run.state().phase(), ShellPhase::Playing);
    assert_eq!(press(&mut run, buttons::ACTION), (4, 1));
    assert_eq!(run.state().phase(), ShellPhase::Ended);

    let mut watched = press(&mut run, buttons::START);
    assert_eq!(run.state().phase(), ShellPhase::Replaying);
    for _ in 0..10 {
        let seen = press(&mut run, 0);
        watched = (watched.0 + seen.0, watched.1 + seen.1);
    }
    assert_eq!(run.state().phase(), ShellPhase::Ended);
    assert_eq!(watched, (0, 1));
}
