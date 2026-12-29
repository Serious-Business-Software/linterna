use game::platform::Lifecycle::{Backgrounded, Resumed};
use game::session::Session;
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, buttons};
use web::lifecycle::TabLifecycle;

struct Probe;

impl Game for Probe {
    type Config = ();
    type State = Vec<u16>;
    const NAME: &'static str = "tab_lifecycle_probe";
    const TICK_RATE: u32 = 60;

    fn init(_: &(), _: u32) -> Result<Self::State, ConfigError> {
        Ok(Vec::new())
    }

    fn tick(state: &mut Self::State, inputs: &Inputs, _: &mut TickCtx) {
        state.push(inputs.players[0].buttons);
    }

    fn hash(state: &Self::State, hash: &mut StateHasher) {
        for &buttons in state {
            hash.write_u32(u32::from(buttons));
        }
    }

    fn draw(_: &Self::State, _: &mut DrawList) {}
}

#[test]
fn tab_edges_record_once_with_neutral_background_input_and_resume_on_the_next_tick() {
    let mut tab = TabLifecycle::new(false);
    let mut session = Session::<Probe>::new((), 1, 1).unwrap();
    session.step(&Inputs::default());

    let [None, Some(background)] = tab.visibility_changed(true, true).unwrap() else {
        panic!("expected one background tick");
    };
    assert!(tab.hidden());
    assert_eq!(background.lifecycle(), Some(Backgrounded));
    assert_eq!(background.players[0].buttons, buttons::BACKGROUNDED);
    assert!(background.fingers.iter().all(Option::is_none));
    tab.background_recorded();
    session.step(&background);
    assert!(tab.visibility_changed(true, true).is_none());

    assert_eq!(tab.visibility_changed(false, true), Some([None; 2]));
    assert!(!tab.hidden());
    assert!(tab.visibility_changed(false, true).is_none());
    let mut live = Inputs::default();
    live.players[0].buttons = buttons::ACTION;
    tab.resume_on_tick(&mut live);
    assert_eq!(live.lifecycle(), Some(Resumed));
    session.step(&live);
    let mut next = Inputs::default();
    tab.resume_on_tick(&mut next);
    assert_eq!(next.lifecycle(), None);
    session.step(&next);

    let replay = session.try_record().unwrap();
    assert_eq!(replay.inputs, [Inputs::default(), background, live, next]);
    let mut replayed = Session::<Probe>::new((), 1, 1).unwrap();
    for input in &replay.inputs {
        replayed.step(input);
    }
    assert_eq!(session.hash(), replayed.hash());
}

#[test]
fn a_second_hide_before_a_frame_preserves_the_first_resume_edge() {
    let mut tab = TabLifecycle::new(false);
    tab.visibility_changed(true, true).unwrap();
    tab.background_recorded();
    tab.visibility_changed(false, true).unwrap();

    let edges = tab.visibility_changed(true, true).unwrap();
    assert_eq!(
        edges.map(|input| input.and_then(|i| i.lifecycle())),
        [Some(Resumed), Some(Backgrounded)]
    );
    tab.background_recorded();
    tab.visibility_changed(false, true).unwrap();
    let mut next = Inputs::default();
    tab.resume_on_tick(&mut next);
    assert_eq!(next.lifecycle(), Some(Resumed));
}

#[test]
fn an_initially_hidden_tab_and_playback_do_not_make_lifecycle_inputs() {
    let mut tab = TabLifecycle::new(true);
    assert_eq!(tab.visibility_changed(false, true), Some([None; 2]));
    let mut next = Inputs::default();
    tab.resume_on_tick(&mut next);
    assert_eq!(next.lifecycle(), None);

    assert_eq!(tab.visibility_changed(true, false), Some([None; 2]));
    assert_eq!(tab.visibility_changed(false, false), Some([None; 2]));
    tab.resume_on_tick(&mut next);
    assert_eq!(next.lifecycle(), None);
}

#[test]
fn replacing_a_hidden_session_leaves_its_pending_resume_behind() {
    let mut tab = TabLifecycle::new(false);
    tab.visibility_changed(true, true).unwrap();
    tab.background_recorded();
    tab.discard_resume();
    tab.visibility_changed(false, true).unwrap();

    let mut live = Inputs::default();
    tab.resume_on_tick(&mut live);
    assert_eq!(live.lifecycle(), None);
}
