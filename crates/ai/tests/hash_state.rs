//! Machine runtimes, blackboards, values and tree runtimes fold into a `StateHasher` through `HashState`.

use ai::{Blackboard, MachineState, StateMachine, TreeRuntime, Value};
use fixed::{Fx, StateHash};
use game::{HashState, StateHasher};

fn finish(f: impl FnOnce(&mut StateHasher)) -> StateHash {
    let mut h = StateHasher::new();
    f(&mut h);
    h.finish()
}

fn is_hash_state<T: HashState>() {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
enum Mode {
    Idle,
    Busy,
}

#[test]
fn runtimes_and_boards_write_what_their_own_hash_writes() {
    let machine = StateMachine::<Mode, u8, ()>::new().transition(Mode::Idle, 1, Mode::Busy);
    let mut mind: MachineState<Mode, u8> = machine.start(Mode::Idle);
    mind.tick();
    machine.send(&mut mind, 1, &mut ()).unwrap();
    assert_eq!(
        finish(|h| h.write(&mind)),
        finish(|h| MachineState::hash(&mind, h))
    );

    let mut board: Blackboard<String> = Blackboard::new();
    board.insert("speed".to_string(), Fx::ONE);
    board.insert("alert".to_string(), true);
    assert_eq!(
        finish(|h| h.write(&board)),
        finish(|h| Blackboard::hash(&board, h))
    );

    let value = Value::Int(4);
    assert_eq!(
        finish(|h| h.write(&value)),
        finish(|h| Value::hash(&value, h))
    );
    is_hash_state::<TreeRuntime>();
}
