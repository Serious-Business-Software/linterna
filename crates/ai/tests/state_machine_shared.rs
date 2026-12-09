//! A machine definition is plain shared data: it can live in a `static`, cross threads and be cloned.

use std::sync::LazyLock;

use ai::StateMachine;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Idle,
    Busy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Start,
    Stop,
}

#[derive(Default)]
struct Ctx {
    allow: bool,
    entered: u32,
}

static RULES: LazyLock<StateMachine<Mode, Event, Ctx>> = LazyLock::new(|| {
    StateMachine::new()
        .transition_if(Mode::Idle, Event::Start, Mode::Busy, |ctx: &Ctx| ctx.allow)
        .transition(Mode::Busy, Event::Stop, Mode::Idle)
        .on_enter(Mode::Busy, |ctx: &mut Ctx| ctx.entered += 1)
});

fn assert_shareable<T: Clone + Send + Sync + 'static>() {}

#[test]
fn a_machine_is_clone_send_and_sync() {
    assert_shareable::<StateMachine<Mode, Event, Ctx>>();
}

#[test]
fn a_static_machine_runs_on_other_threads() {
    let handles: Vec<_> = (0..2)
        .map(|_| {
            std::thread::spawn(|| {
                let mut runtime = RULES.start(Mode::Idle);
                let mut ctx = Ctx {
                    allow: true,
                    ..Ctx::default()
                };
                RULES.send(&mut runtime, Event::Start, &mut ctx).unwrap();
                (runtime.state(), ctx.entered)
            })
        })
        .collect();
    for handle in handles {
        assert_eq!(handle.join().unwrap(), (Mode::Busy, 1));
    }
}

#[test]
fn a_cloned_machine_keeps_its_guards_and_hooks() {
    let copy = RULES.clone();
    let mut runtime = copy.start(Mode::Idle);
    let mut ctx = Ctx::default();
    assert!(copy.send(&mut runtime, Event::Start, &mut ctx).is_err());
    ctx.allow = true;
    copy.send(&mut runtime, Event::Start, &mut ctx).unwrap();
    copy.send(&mut runtime, Event::Stop, &mut ctx).unwrap();
    assert_eq!(runtime.state(), Mode::Idle);
    assert_eq!(ctx.entered, 1);
    assert_eq!(runtime.history().len(), 2);
}
