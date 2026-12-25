//! Host events, binding contracts, and fixed per-tick input coordination.

#[cfg(not(target_arch = "wasm32"))]
pub mod desktop;

mod android_haptics;
mod android_motion;
mod apple_motion;
mod finger_places;
mod frame;
mod gestures;
mod haptics;
mod hid_keys;
mod host;
mod legacy;
mod live;
mod map;
mod motion;
mod mouse_tilt;
mod panel;
mod profile;
mod prompt;
mod resolver;
mod settings;
mod state;
mod store;
mod text;
mod touch;
mod touch_pad;
mod touch_pointer;
mod touch_saved;

pub use android_haptics::*;
pub use android_motion::*;
pub use apple_motion::*;
pub use finger_places::*;
pub use frame::*;
pub use gestures::*;
pub use haptics::*;
pub use hid_keys::*;
pub use host::*;
pub use legacy::*;
pub use live::*;
pub use map::*;
pub use motion::*;
pub use mouse_tilt::*;
pub use panel::*;
pub use profile::*;
pub use prompt::*;
pub use resolver::*;
pub use settings::*;
pub use state::*;
pub use store::*;
pub use text::*;
pub use touch::*;
pub use touch_pad::*;
pub use touch_pointer::*;
pub use touch_saved::*;
