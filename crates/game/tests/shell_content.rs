//! MD-8, conformance test 9: a `Session<Shell<G>>` with content behaves like a `Session<G>` with it (mods and runtime
//! content contract, rule 16a).

use game::content::{ContentLibrary, ContentSet, Limits, Mismatch, Pack};
use game::session::{Session, SessionError};
use game::shell::RunEnd;
use game::{
    ConfigError, DrawList, Game, Inputs, Shell, ShellPhase, StateHasher, TickCtx, View, WorldPos,
    buttons,
};
use serde::Serialize;

/// A run of three ticks that starts from `start.json` in its packs (or its config) and adds `step.json` (or 1).
struct Runner;

#[derive(Clone, Serialize)]
struct RunnerState {
    value: i64,
    ticks: u32,
}

impl Game for Runner {
    type Config = i64;
    type State = RunnerState;
    const NAME: &'static str = "runner";
    const TICK_RATE: u32 = 60;

    fn init(config: &i64, _: u32) -> Result<RunnerState, ConfigError> {
        Ok(RunnerState {
            value: *config,
            ticks: 0,
        })
    }

    fn init_content(
        config: &i64,
        _: u32,
        _: Option<&game::launch::LaunchContext>,
        content: &ContentSet,
    ) -> Result<RunnerState, ConfigError> {
        let start = content.json::<i64>("start.json").ok().flatten();
        Ok(RunnerState {
            value: start.unwrap_or(*config),
            ticks: 0,
        })
    }

    fn tick(state: &mut RunnerState, _: &Inputs, ctx: &mut TickCtx) {
        state.ticks += 1;
        state.value += ctx
            .content()
            .json::<i64>("step.json")
            .ok()
            .flatten()
            .unwrap_or(1);
        if ctx.content().file("log.txt").is_some() {
            ctx.mod_log(1, "inner".into());
        }
    }

    fn hash(state: &RunnerState, h: &mut StateHasher) {
        h.write_u32(state.value as u32);
        h.write_u32(state.ticks);
    }

    fn draw(_: &RunnerState, _: &mut DrawList) {}

    fn view(_: &RunnerState) -> View {
        View {
            center: WorldPos::default(),
            half_height: game::Fx::ONE,
        }
    }

    fn run_end(state: &RunnerState) -> Option<RunEnd> {
        (state.ticks >= 3).then(|| RunEnd {
            title: "Done".into(),
            details: Vec::new(),
        })
    }
}

fn pack() -> Pack {
    let json = r#"{"format":1,"id":"big","version":"1.0.0","game":"runner","title":"T"}"#;
    let files = [
        ("start.json", "100"),
        ("step.json", "10"),
        ("log.txt", "on"),
    ]
    .iter()
    .map(|(p, b)| (p.to_string(), b.as_bytes().to_vec()))
    .collect();
    Pack::from_files("big", json.as_bytes(), files, &Limits::DEFAULT).unwrap()
}

fn set() -> ContentSet {
    ContentSet::new("runner", vec![pack()], &Limits::DEFAULT).unwrap()
}

fn press(button: u16) -> Inputs {
    let mut input = Inputs::default();
    input.players[0].buttons = button;
    input
}

fn down() -> Inputs {
    let mut input = Inputs::default();
    input.players[0].axis[1] = -1;
    input
}

#[test]
fn the_inner_game_gets_the_content_across_runs() {
    let mut s = Session::<Shell<Runner>>::with_content(5, 2, None, set(), 8).unwrap();
    assert_eq!(s.state().inner().value, 100);
    s.step(&press(buttons::START));
    assert_eq!(s.state().phase(), ShellPhase::Playing);
    s.step(&Inputs::default());
    assert_eq!(s.state().inner().value, 110);
    assert_eq!(s.mod_logs(), &[(1, "inner".to_string())]);
    s.step(&Inputs::default());
    s.step(&Inputs::default());
    assert_eq!(s.state().phase(), ShellPhase::Ended);
    s.step(&down());
    s.step(&Inputs::default());
    s.step(&press(buttons::START));
    assert_eq!(s.state().phase(), ShellPhase::Playing);
    assert_eq!(
        s.state().inner().value,
        100,
        "a new run starts from the pack again"
    );
}

#[test]
fn a_slot_with_content_reloads_only_with_its_library() {
    let mut s = Session::<Shell<Runner>>::with_content(5, 2, None, set(), 8).unwrap();
    s.step(&press(buttons::START));
    s.step(&Inputs::default());
    let slot = s.state().save();
    assert!(slot.content.is_some());
    let mut library = ContentLibrary::new();
    library.add(pack());
    let loaded = Shell::<Runner>::load_session_in(slot.clone(), &library, 8).unwrap();
    assert_eq!(loaded.hash(), s.hash());
    assert!(matches!(
        Shell::<Runner>::load_session(slot.clone(), 8),
        Err(SessionError::Content(Mismatch::Missing { .. }))
    ));
    assert!(matches!(
        Shell::<Runner>::load(slot.clone()),
        Err(SessionError::Content(_))
    ));
    let mut empty = slot;
    empty.content.as_mut().unwrap().packs.clear();
    assert!(Shell::<Runner>::load_session_in(empty, &library, 8).is_err());
}

#[test]
fn a_shell_without_content_is_unchanged() {
    let mut old = Session::<Shell<Runner>>::new(5, 2, 8).unwrap();
    let mut new =
        Session::<Shell<Runner>>::with_content(5, 2, None, ContentSet::empty(), 8).unwrap();
    for input in [press(buttons::START), Inputs::default(), Inputs::default()] {
        assert_eq!(old.step(&input), new.step(&input));
    }
    assert_eq!(old.state_json().unwrap(), new.state_json().unwrap());
    let slot = new.state().save();
    assert!(slot.content.is_none());
    assert!(!slot.to_json().unwrap().contains("content"));
    assert_eq!(Shell::<Runner>::load(slot).unwrap().inner().value, 7);
}
