#![forbid(unsafe_code)]

pub mod fx;
pub mod ops;
pub mod sqrt;
pub mod vec2;

pub use fx::{Fx, ParseFxError};
pub use sqrt::isqrt_u64;
pub use vec2::Vec2Fx;
