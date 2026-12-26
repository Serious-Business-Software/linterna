//! Sound for a device that plays 16-bit stereo at 44,100 samples a second, in whole numbers.

mod channel;
mod mixer;
mod wave;

pub use channel::{Feed, Tap, channel};
pub use mixer::{Bus, FULL, Mixer, Play, RATE, VOICES};
pub use wave::Wave;
