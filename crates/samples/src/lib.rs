//! Small complete games built only on `linterna`. Each module is one game; `src/bin` plays it in a window
//! (`cargo run -p samples --bin dodge`) and `tests/` drives it headlessly through a `Session`, which is how
//! a Linterna game is tested: same config, seed and inputs, same hash.

#![forbid(unsafe_code)]

pub mod dodge;
pub mod platformer;
