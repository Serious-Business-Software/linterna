//! Host events, binding contracts, and fixed per-tick input coordination.

#[cfg(not(target_arch = "wasm32"))]
pub mod desktop;

mod gestures;
mod host;
mod legacy;
mod live;
mod map;
mod resolver;
mod state;
mod text;
mod touch;

pub use gestures::*;
pub use host::*;
pub use legacy::*;
pub use live::*;
pub use map::*;
pub use resolver::*;
pub use state::*;
pub use text::*;
pub use touch::*;
