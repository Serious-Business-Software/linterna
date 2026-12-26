#![forbid(unsafe_code)]
// `core` and `alloc` only, so the same numbers run on a handheld with no operating system. The `std` feature is on by
// default and changes nothing here; it exists so every core crate is asked for the same way.
#![no_std]

#[macro_use]
extern crate alloc;

pub mod affine;
pub mod affine3;
pub mod angle;
mod atan;
pub mod collide;
pub mod decimal;
pub mod ease;
pub mod fx;
pub mod hash;
pub mod ieee754;
mod operators;
pub mod ops;
pub mod quat;
mod quat_interp;
pub mod rng;
pub mod sat;
pub mod spatial3;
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
pub use ieee754::{
    Ieee754Error, ieee754_le_quat, ieee754_le_vec3, ieee754_u32_to_fx, ieee754_u32_to_micros,
    ieee754_u32_to_q30,
};
pub use quat::QuatFx;
pub use rng::Rng;
pub use sat::Sat;
pub use spatial3::{Aabb3, Frustum3, Plane3, Ray3, RayHit3};
pub use sqrt::{isqrt_u64, isqrt_u128};
pub use vec2::Vec2Fx;
pub use vec3::Vec3Fx;
pub use world::{CHUNK_MASK, CHUNK_SHIFT, MAX_CHUNK_DELTA, WorldPos};
pub use world3::WorldPos3;
