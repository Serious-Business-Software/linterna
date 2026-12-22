---
title: "AI in a game"
weight: 240
description: "Keep a guard or other agent as a deterministic state machine with a blackboard in your game state, using linterna::ai, with a note on behaviour trees and utility scoring."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers game AI with `linterna::ai`, which has a `StateMachine` for modes and a `Blackboard` for what an agent remembers. The machine is the rules, built once; each agent keeps a `MachineState` (its current mode) and its own `Blackboard`, both of which serialize and hash, so they live in your state:

```rust,fragment
use linterna::ai::{Blackboard, MachineState, StateMachine};
use linterna::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode { Patrol, Chase }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cue { Spotted, Lost }

fn rules() -> StateMachine<Mode, Cue, Blackboard> {
    StateMachine::new()
        .transition(Mode::Patrol, Cue::Spotted, Mode::Chase)
        .transition(Mode::Chase, Cue::Lost, Mode::Patrol)
        .on_enter(Mode::Chase, |board: &mut Blackboard| {
            let alarms = board.get_i32("alarms").unwrap_or(0);
            board.insert("alarms".to_string(), alarms + 1);
        })
}

// The rules are shareable data (`Clone`, and `Send + Sync`), so build them once in a static.
static RULES: std::sync::LazyLock<StateMachine<Mode, Cue, Blackboard>> = std::sync::LazyLock::new(rules);

#[derive(Clone, Serialize)]
pub struct Guard {
    pub mind: MachineState<Mode, Cue>,
    pub board: Blackboard,
}

impl Guard {
    pub fn new() -> Guard {
        Guard {
            mind: RULES.start(Mode::Patrol),
            board: Blackboard::new(),
        }
    }

    /// Call from `tick`.
    pub fn think(&mut self, sees_player: bool) {
        let cue = if sees_player { Cue::Spotted } else { Cue::Lost };
        // `send` refuses a cue with no rule from the current mode (Spotted while chasing); that is fine here.
        let _ = RULES.send(&mut self.mind, cue, &mut self.board);
        self.mind.tick();
    }
}

/// Your game's `hash` calls `h.write(&guard)`.
impl HashState for Guard {
    fn hash(&self, h: &mut StateHasher) {
        h.write(&self.mind);
        h.write(&self.board);
    }
}
```

`self.mind.state()` is the current mode and `ticks_in_state()` how long it has lasted. `transition_if` adds a rule with a guard that reads the context you pass to `send` (here the blackboard), and `on_exit` is the counterpart of `on_enter`. Rules are tried in the order added and the first match wins. `crates/ai/tests/guard_example.rs` is a full example: a guard that patrols, chases what it sees and searches where it lost it.

## Behaviour trees

For an agent whose choices nest (try this, else that, keep doing it while it runs), the same crate has behaviour trees. A `BehaviorTree` (also spelled `BehaviourTree`) is built once with `TreeBuilder` and holds no per-agent data. Each agent keeps a `TreeRuntime`, which serializes and hashes like the machine's `MachineState`, so it lives in your state. A tick returns a `Status` of `Success`, `Failure` or `Running`, and a `Running` child is resumed on the next tick:

```rust,fragment
use linterna::ai::{BehaviorTree, Status, TreeRuntime};

struct Senses { sees_player: bool, at_post: bool, chased: u32 }

fn guard_tree() -> BehaviorTree<Senses> {
    BehaviorTree::<Senses>::builder()
        .selector()                       // the first child that does not fail wins
            .sequence()
                .condition(|s: &Senses| s.sees_player)
                .action(|s: &mut Senses| { s.chased += 1; Status::Running })
            .end()
            .action(|s: &mut Senses| if s.at_post { Status::Success } else { Status::Running })
        .end()
        .build()
}

// Build the tree once. Each agent keeps a `TreeRuntime` made with `tree.runtime()` in its state.
// In tick: `let status = tree.tick(&mut agent.runtime, &mut senses);`
```

The builder also has `parallel(ParallelPolicy)`, `inverter`, `succeeder`, `repeat(times)`, `repeat_until_failure`, `cooldown(ticks)` and `timeout(ticks)`, which wrap the next child, and `leaf` for your own `Leaf` type. Close each node with `end`; `build` closes any still open. Ticking a tree with a runtime made for another tree panics.

## Utility scoring

To choose between options by how much each is wanted, score them. A `Consideration` is an input in 0 to 1 (an `Fx`), a weight and a response `Curve` (`Linear`, `Step`, the quad and cubic eases, `OutBack`). An option is a list of them, and `Combine::Multiply` or `Combine::Average` turns the list into one score:

```rust,fragment
use linterna::ai::{Combine, Consideration, Curve, UtilityOption, choose_best};
use linterna::prelude::*;

let flee = UtilityOption::new()
    .with(Consideration::new(danger, Fx::ONE, Curve::OutQuad));
let eat = UtilityOption::new()
    .with(Consideration::new(hunger, Fx::ONE, Curve::Linear))
    .with(Consideration::new(Fx::ONE - danger, Fx::ONE, Curve::Linear));
let choice = choose_best(&[flee, eat], Combine::Multiply); // Some(index), the lowest index on a tie
```

`score_options` gives the scores themselves and `pick_best` picks from scores. `choose_weighted` and `pick_weighted` pick in proportion to the scores using a seed, a tick, an id and a stream, so the same state always picks the same option. None of it uses floats or unordered iteration. The tests in `crates/ai/tests` show real use of each part.

## AI that plays your game for measurement

Everything above is AI inside the game, for the characters. A separate kind of bot plays the whole game from outside, as a player with a skill level, so the engine can measure how hard the game is. See [Design by goals](design-by-goals.md).
