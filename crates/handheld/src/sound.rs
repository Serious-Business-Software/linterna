//! Sound for a device that plays 16-bit stereo at 44,100 samples a second, in whole numbers. A game keeps the
//! `audio.json` it has on a computer; [`Bank`] reads the part of it that is carried here and says what is not.

mod bank;
mod channel;
mod mixer;
mod wave;

pub use bank::Bank;
pub use channel::{Feed, Tap, channel};
pub use mixer::{Bus, FULL, Mixer, Play, RATE, VOICES};
pub use wave::Wave;
