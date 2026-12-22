#![forbid(unsafe_code)]

pub mod affine;
pub mod affine3;
pub mod angle;
mod atan;
pub mod collide;
pub mod decimal;
pub mod ease;
pub mod fx;
pub mod hash;
mod operators;
pub mod ops;
pub mod quat;
mod quat_interp;
pub mod rng;
pub mod sat;
pub mod sqrt;
pub mod vec2;
pub mod vec3;
pub mod world;
pub mod world3;

pub use affine::Affine;
pub use affine3::Affine3;
pub use angle::Angle;
pub use collide::{Aabb, Contact, circle_vs_aabb, circle_vs_circle, reflect};
pub use decimal::{decimal_product_scaled, decimal_scaled};
pub use ease::{Ease, Tween, ease};
pub use fx::{Fx, ParseFxError};
pub use hash::{StateHash, mix32, rand, rand_below};
pub use quat::QuatFx;
pub use rng::Rng;
pub use sat::Sat;
pub use sqrt::{isqrt_u64, isqrt_u128};
pub use vec2::Vec2Fx;
pub use vec3::Vec3Fx;
pub use world::{CHUNK_MASK, CHUNK_SHIFT, MAX_CHUNK_DELTA, WorldPos};
pub use world3::WorldPos3;
