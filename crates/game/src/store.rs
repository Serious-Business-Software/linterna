//! App Store screenshot scenes (Q3-3): what `cargo xtask screenshots <game> --app-store` captures, chosen by each
//! game with [`Game::store_scenes`](crate::Game::store_scenes).

use crate::input::Inputs;
use crate::prelude::*;

/// One App Store screenshot: a name for its file and the inputs that reach it from the game's start, one per tick.
/// No inputs is the first state, which for most games is the title.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreScene {
    /// The file name's stem, such as `title` or `level-3`.
    pub name: String,
    /// The inputs stepped from tick 0, one per tick; the capture shows the state after the last.
    pub inputs: Vec<Inputs>,
}

impl StoreScene {
    /// The game's first state, named `name`.
    pub fn new(name: &str) -> StoreScene {
        StoreScene {
            name: name.to_string(),
            inputs: Vec::new(),
        }
    }

    /// Then `inputs` held for `ticks` ticks.
    pub fn hold(mut self, inputs: Inputs, ticks: u32) -> StoreScene {
        self.inputs
            .extend(core::iter::repeat_n(inputs, ticks as usize));
        self
    }

    /// Then `ticks` ticks with no input.
    pub fn wait(self, ticks: u32) -> StoreScene {
        self.hold(Inputs::default(), ticks)
    }
}
