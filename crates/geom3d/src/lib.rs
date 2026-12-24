#![forbid(unsafe_code)]

pub mod shapes;

pub use shapes::{
    Contact3, Convex3, capsule_vs_sphere, obb_vs_obb_sat, sphere_vs_obb, sphere_vs_sphere,
};
