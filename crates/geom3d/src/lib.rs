#![forbid(unsafe_code)]

pub mod gjk;
pub mod gjk_epa;
pub mod shapes;

pub use gjk::{GJK_MAX_ITERS, intersects_convex3};
pub use gjk_epa::{EPA_MAX_FACES, contact_convex3};
pub use shapes::{
    Contact3, Convex3, capsule_vs_sphere, obb_vs_obb_sat, sphere_vs_obb, sphere_vs_sphere,
};
