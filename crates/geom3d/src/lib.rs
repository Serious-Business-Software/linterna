#![forbid(unsafe_code)]
// `core` and `alloc` only, so that `field3d` can use these triangles on a handheld with no operating system.
#![no_std]

extern crate alloc;

pub mod bvh;
pub mod cast;
pub mod gjk;
pub mod gjk_epa;
pub mod heightfield;
pub mod shapes;
pub mod tri;

pub use bvh::TriMesh3;
pub use cast::{CAST3_STEP_BUDGET, CastHit3, cast_against_trimesh3, cast_convex3};
pub use gjk::{GJK_MAX_ITERS, intersects_convex3};
pub use gjk_epa::{EPA_MAX_FACES, contact_convex3};
pub use heightfield::HeightField3;
pub use shapes::{
    Contact3, Convex3, capsule_vs_sphere, obb_vs_obb_sat, sphere_vs_obb, sphere_vs_sphere,
};
pub use tri::{
    Geom3dError, capsule_vs_triangle, closest_on_triangle, convex_vs_triangle, ray_triangle,
    segment_triangle_closest, sphere_vs_triangle, triangle_normal,
};
