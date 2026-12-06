use ai::{BehaviourTree, StateMachine, Status};
use serde::{Deserialize, Serialize};

const SEARCH_TICKS: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Mode {
    Patrol,
    Chase,
    Search,
    Return,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum GuardEvent {
    Spotted,
    Lost,
    SearchDone,
    Returned,
}

#[derive(Default)]
struct World {
    tick: u32,
    sees: bool,
    last_known: i32,
    search_left: u32,
    mode: Mode,
    decisions: Vec<Mode>,
}

#[allow(clippy::derivable_impls)]
impl Default for Mode {
    fn default() -> Self {
        Mode::Patrol
    }
}

fn sees(tick: u32) -> bool {
    (10..=14).contains(&tick) || (24..=25).contains(&tick) || (40..=44).contains(&tick)
}

fn guard_machine() -> StateMachine<Mode, GuardEvent, World> {
    let machine: StateMachine<Mode, GuardEvent, World> = StateMachine::new();
    machine
        .with_history_limit(8)
        .transition_if(Mode::Patrol, GuardEvent::Spotted, Mode::Chase, |world| {
            world.sees
        })
        .transition_if(Mode::Chase, GuardEvent::Lost, Mode::Search, |world| {
            !world.sees
        })
        .transition_if(Mode::Search, GuardEvent::Spotted, Mode::Chase, |world| {
            world.sees
        })
        .transition_if(
            Mode::Search,
            GuardEvent::SearchDone,
            Mode::Return,
            |world| world.search_left == 0,
        )
        .transition_if(Mode::Return, GuardEvent::Spotted, Mode::Chase, |world| {
            world.sees
        })
        .transition(Mode::Return, GuardEvent::Returned, Mode::Patrol)
        .on_enter(Mode::Search, |world| world.search_left = SEARCH_TICKS)
}

fn step_machine(
    machine: &StateMachine<Mode, GuardEvent, World>,
    runtime: &mut ai::MachineState<Mode, GuardEvent>,
    world: &mut World,
) {
    runtime.tick();
    if world.sees && runtime.state() != Mode::Chase {
        machine.send(runtime, GuardEvent::Spotted, world).unwrap();
    } else if !world.sees && runtime.state() == Mode::Chase {
        machine.send(runtime, GuardEvent::Lost, world).unwrap();
    } else if runtime.state() == Mode::Search {
        world.search_left = world.search_left.saturating_sub(1);
        if world.search_left == 0 {
            machine
                .send(runtime, GuardEvent::SearchDone, world)
                .unwrap();
        }
    } else if runtime.state() == Mode::Return {
        machine.send(runtime, GuardEvent::Returned, world).unwrap();
    }
    world.mode = runtime.state();
    world.decisions.push(world.mode);
}

fn guard_tree() -> BehaviourTree<World> {
    BehaviourTree::<World>::builder()
        .selector()
        .sequence()
        .condition(|world| world.sees)
        .action(|world| {
            world.mode = Mode::Chase;
            world.decisions.push(Mode::Chase);
            Status::Success
        })
        .end()
        .sequence()
        .condition(|world| !world.sees && world.mode == Mode::Chase)
        .action(|world| {
            world.mode = Mode::Search;
            world.search_left = SEARCH_TICKS;
            world.decisions.push(Mode::Search);
            Status::Success
        })
        .end()
        .sequence()
        .condition(|world| world.mode == Mode::Search)
        .action(|world| {
            if world.search_left <= 1 {
                world.search_left = 0;
                world.mode = Mode::Return;
                world.decisions.push(Mode::Return);
            } else {
                world.search_left -= 1;
                world.decisions.push(Mode::Search);
            }
            Status::Success
        })
        .end()
        .sequence()
        .condition(|world| world.mode == Mode::Return)
        .action(|world| {
            world.mode = Mode::Patrol;
            world.decisions.push(Mode::Patrol);
            Status::Success
        })
        .end()
        .action(|world| {
            world.decisions.push(Mode::Patrol);
            Status::Success
        })
        .end()
        .build()
}

#[test]
fn state_machine_and_behaviour_tree_make_the_same_guard_decisions() {
    let machine = guard_machine();
    let mut machine_runtime = machine.start(Mode::Patrol);
    let mut machine_world = World::default();

    let tree = guard_tree();
    let mut tree_runtime = tree.runtime();
    let mut tree_world = World::default();

    for tick in 0..60 {
        for world in [&mut machine_world, &mut tree_world] {
            world.tick = tick;
            world.sees = sees(tick);
            if world.sees {
                world.last_known = tick as i32;
            }
        }

        step_machine(&machine, &mut machine_runtime, &mut machine_world);
        assert_eq!(
            tree.tick(&mut tree_runtime, &mut tree_world),
            Status::Success
        );

        assert_eq!(
            machine_world.decisions, tree_world.decisions,
            "decision history differs at tick {tick}"
        );
        assert_eq!(machine_world.mode, tree_world.mode, "mode at tick {tick}");
        assert_eq!(
            machine_world.search_left, tree_world.search_left,
            "search timer at tick {tick}"
        );
        assert_eq!(
            machine_world.last_known, tree_world.last_known,
            "last known position at tick {tick}"
        );
    }

    assert!(machine_world.decisions.contains(&Mode::Chase));
    assert!(machine_world.decisions.contains(&Mode::Search));
    assert!(machine_world.decisions.contains(&Mode::Return));
    assert!(machine_world.decisions.contains(&Mode::Patrol));
}
