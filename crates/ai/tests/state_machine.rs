use ai::{MachineState, StateMachine, TransitionError};
use game::StateHasher;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum State {
    Idle,
    Run,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Event {
    Go,
    Stop,
    Finish,
    Unknown,
}

#[derive(Default)]
struct Ctx {
    log: Vec<&'static str>,
    allow: bool,
}

fn machine() -> StateMachine<State, Event, Ctx> {
    let machine: StateMachine<State, Event, Ctx> = StateMachine::new();
    machine
        .with_history_limit(3)
        .transition(State::Idle, Event::Go, State::Run)
        .transition_if(State::Run, Event::Stop, State::Done, |ctx| ctx.allow)
        .transition(State::Run, Event::Finish, State::Done)
        .transition(State::Done, Event::Go, State::Idle)
        .on_enter(State::Run, |ctx| ctx.log.push("enter run"))
        .on_exit(State::Run, |ctx| ctx.log.push("exit run"))
        .on_enter(State::Done, |ctx| ctx.log.push("enter done"))
}

#[test]
fn transitions_guards_and_hooks_fire_in_order() {
    let machine = machine();
    let mut state = machine.start(State::Idle);
    let mut ctx = Ctx::default();

    assert_eq!(state.state(), State::Idle);
    assert_eq!(state.ticks_in_state(), 0);
    state.tick();
    state.tick();
    assert_eq!(state.ticks_in_state(), 2);

    let record = machine.send(&mut state, Event::Go, &mut ctx).unwrap();
    assert_eq!(record.from, State::Idle);
    assert_eq!(record.event, Event::Go);
    assert_eq!(record.to, State::Run);
    assert_eq!(state.state(), State::Run);
    assert_eq!(state.ticks_in_state(), 0);
    assert_eq!(ctx.log, ["enter run"]);

    let error = machine.send(&mut state, Event::Stop, &mut ctx).unwrap_err();
    assert_eq!(
        error,
        TransitionError::NoTransition {
            state: State::Run,
            event: Event::Stop,
        }
    );
    assert_eq!(state.state(), State::Run);

    ctx.allow = true;
    machine.send(&mut state, Event::Stop, &mut ctx).unwrap();
    assert_eq!(state.state(), State::Done);
    assert_eq!(ctx.log, ["enter run", "exit run", "enter done"]);
    assert_eq!(state.history().len(), 2);
}

#[test]
fn first_matching_guard_wins() {
    let machine = StateMachine::<State, Event, Ctx>::new()
        .transition_if(State::Idle, Event::Go, State::Done, |_| false)
        .transition_if(State::Idle, Event::Go, State::Run, |ctx| ctx.allow)
        .transition_if(State::Idle, Event::Go, State::Done, |_| true);
    let mut state = machine.start(State::Idle);
    let mut ctx = Ctx {
        allow: true,
        ..Ctx::default()
    };

    machine.send(&mut state, Event::Go, &mut ctx).unwrap();
    assert_eq!(state.state(), State::Run);
}

#[test]
fn history_is_bounded_and_keeps_the_newest_records() {
    let machine = StateMachine::<State, Event, Ctx>::new()
        .with_history_limit(2)
        .transition(State::Idle, Event::Go, State::Run)
        .transition(State::Run, Event::Stop, State::Idle)
        .transition(State::Idle, Event::Finish, State::Done)
        .transition(State::Done, Event::Go, State::Idle);
    let mut state = machine.start(State::Idle);
    let mut ctx = Ctx::default();

    machine.send(&mut state, Event::Go, &mut ctx).unwrap();
    state.tick();
    machine.send(&mut state, Event::Stop, &mut ctx).unwrap();
    state.tick();
    machine.send(&mut state, Event::Finish, &mut ctx).unwrap();
    state.tick();
    machine.send(&mut state, Event::Go, &mut ctx).unwrap();

    let history = state.history();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].from, State::Idle);
    assert_eq!(history[0].to, State::Done);
    assert_eq!(history[1].from, State::Done);
    assert_eq!(history[1].to, State::Idle);
}

#[test]
fn state_round_trips_through_serde_and_hashes_identically() {
    let machine = machine();
    let mut state = machine.start(State::Idle);
    let mut ctx = Ctx::default();
    state.tick();
    machine.send(&mut state, Event::Go, &mut ctx).unwrap();
    state.tick();
    state.tick();

    let json = serde_json::to_string(&state).unwrap();
    let restored: MachineState<State, Event> = serde_json::from_str(&json).unwrap();
    assert_eq!(restored, state);

    let mut before = StateHasher::new();
    state.hash(&mut before);
    let mut after = StateHasher::new();
    restored.hash(&mut after);
    assert_eq!(before.finish(), after.finish());
}
