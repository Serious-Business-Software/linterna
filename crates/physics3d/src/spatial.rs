use crate::field_sets::is_ground;
use crate::types::{BodyKind3d, ColliderShape3d};
use crate::world::FixedPhysics3d;
use fixed::{Aabb3, Fx, QuatFx, Vec3Fx};
use game::d3::{ColliderRole3d, SpatialBody3d, SpatialShape3d, SpatialWorld3d};
use geom3d::Convex3;

impl FixedPhysics3d {
    pub fn describe_spatial(&self, out: &mut SpatialWorld3d) {
        // Ground is measured from the zero point of the world, so what stands on it is too.
        let ground = self.colliders.values().any(is_ground);
        let zero = self.zero_point().filter(|_| ground).unwrap_or_default();
        for (&cid, col) in &self.colliders {
            let Some(body) = self.bodies.get(&col.def.body) else {
                continue;
            };
            if let ColliderShape3d::Field(field) = &col.def.shape {
                out.push_field(cid.0 as u32, field.clone());
                continue;
            }
            let role = if col.def.is_sensor {
                ColliderRole3d::Trigger
            } else {
                match body.kind {
                    BodyKind3d::Dynamic { .. } => ColliderRole3d::Dynamic,
                    BodyKind3d::Kinematic | BodyKind3d::Static => ColliderRole3d::Static,
                }
            };
            let (center, rot) = self.collider_pose(&body.pose, &col.def);
            let center = center.sub_sat(zero);
            let shape = match &col.def.shape {
                ColliderShape3d::Convex(Convex3::Sphere { radius }) => SpatialShape3d::Sphere {
                    center,
                    radius: *radius,
                },
                ColliderShape3d::Convex(Convex3::Box3 { half_extents }) => SpatialShape3d::Box {
                    center,
                    half_extents: *half_extents,
                    rot,
                },
                ColliderShape3d::Convex(Convex3::CapsuleY {
                    half_height,
                    radius,
                }) if rot == QuatFx::IDENTITY => {
                    let ext = half_height.add_sat(*radius);
                    SpatialShape3d::CapsuleY {
                        base: center.sub_sat(Vec3Fx::new(Fx::ZERO, ext, Fx::ZERO)),
                        radius: *radius,
                        height: ext.mul_sat(Fx::from_int(2)),
                    }
                }
                _ => SpatialShape3d::Aabb(Aabb3 {
                    min: col.world_aabb.min.sub_sat(zero),
                    max: col.world_aabb.max.sub_sat(zero),
                }),
            };
            out.push_body(SpatialBody3d {
                draw_id: cid.0 as u32,
                role,
                shape,
            });
        }
    }
}
