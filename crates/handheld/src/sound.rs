//! Sound for a device that plays 16-bit stereo at 44,100 samples a second, in whole numbers.

mod channel;
mod wave;

pub use channel::{Feed, Tap, channel};
pub use wave::Wave;
