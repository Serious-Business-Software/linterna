//! Host-side screen-reader semantic tree, action mapping, and announcement dispatch.
//! Nothing in this module enters simulation state, `StateHash`, or `UiTree::describe`.

mod types;

pub use game::a11y::{A11yRole, Politeness, SoundSide};
pub use types::{A11yAction, A11yId, A11yNode, A11yState, A11yTree, LiveEntry};
