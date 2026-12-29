use crate::d3::field::Field3;
use crate::prelude::*;
use fixed::{Aabb3, Affine3, Fx, QuatFx, Vec3Fx, WorldPos3};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColliderRole3d {
    Static,
    Dynamic,
    Trigger,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpatialShape3d {
    Aabb(Aabb3),
    Sphere {
        center: Vec3Fx,
        radius: Fx,
    },
    CapsuleY {
        base: Vec3Fx,
        radius: Fx,
        height: Fx,
    },
    Box {
        center: Vec3Fx,
        half_extents: Vec3Fx,
        rot: QuatFx,
    },
}

impl SpatialShape3d {
    pub fn bounds(&self) -> Aabb3 {
        match *self {
            Self::Aabb(aabb) => aabb,
            Self::Sphere { center, radius } => {
                Aabb3::from_center_half_extents(center, Vec3Fx::splat(radius))
            }
            Self::CapsuleY {
                base,
                radius,
                height,
            } => Aabb3 {
                min: base.add_sat(Vec3Fx::new(-radius, Fx::ZERO, -radius)),
                max: base.add_sat(Vec3Fx::new(radius, height, radius)),
            },
            Self::Box {
                center,
                half_extents,
                rot,
            } => Aabb3::from_center_half_extents(Vec3Fx::ZERO, half_extents)
                .transformed_bounds(Affine3::from_trs(center, rot, Vec3Fx::ONE)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpatialBody3d {
    pub draw_id: u32,
    pub role: ColliderRole3d,
    pub shape: SpatialShape3d,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Landmark3d {
    pub name: String,
    pub pos: WorldPos3,
    pub rot: QuatFx,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NavTri3d {
    pub verts: [Vec3Fx; 3],
    pub walkable: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpatialWorld3d {
    pub bodies: Vec<SpatialBody3d>,
    pub landmarks: Vec<Landmark3d>,
    pub nav_tris: Vec<NavTri3d>,
    /// Ground that can be dug, each with its draw id.
    pub fields: Vec<(u32, Field3)>,
}

impl SpatialWorld3d {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.bodies.clear();
        self.landmarks.clear();
        self.nav_tris.clear();
        self.fields.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.bodies.is_empty()
            && self.landmarks.is_empty()
            && self.nav_tris.is_empty()
            && self.fields.is_empty()
    }

    pub fn push_body(&mut self, body: SpatialBody3d) {
        self.bodies.push(body);
    }

    pub fn push_aabb(&mut self, draw_id: u32, role: ColliderRole3d, aabb: Aabb3) {
        self.bodies.push(SpatialBody3d {
            draw_id,
            role,
            shape: SpatialShape3d::Aabb(aabb),
        });
    }

    /// Ground that can be dug. A clone shares it, so this is quick.
    pub fn push_field(&mut self, draw_id: u32, field: Field3) {
        self.fields.push((draw_id, field));
    }

    pub fn push_landmark(&mut self, name: impl Into<String>, pos: WorldPos3, rot: QuatFx) {
        self.landmarks.push(Landmark3d {
            name: name.into(),
            pos,
            rot,
        });
    }

    pub fn push_nav_tri(&mut self, verts: [Vec3Fx; 3], walkable: bool) {
        self.nav_tris.push(NavTri3d { verts, walkable });
    }
}
