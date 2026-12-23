//! Emits `DrawList3d` visuals and `SpatialWorld3d` colliders/landmarks from a [`Scene3d`].

use crate::Scene3d;
use crate::format::{ColliderKindDoc, LightKindDoc, MaterialDoc, NodePayload, PrimitiveKind};
use fixed::{Aabb3, Affine3, Angle, Fx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, ColliderRole3d, DrawItem3d, DrawList3d, Light3dKind, Material3d, Pose3d, Primitive3d,
    Projection3d, Shading3d, SpatialWorld3d,
};
use game::render::Viewport;
use game::{Color, Rgba};

fn to_rgba(c: [u8; 4]) -> Rgba {
    Rgba::new(c[0], c[1], c[2], c[3])
}

fn to_material(m: Option<&MaterialDoc>) -> Material3d {
    let Some(m) = m else {
        return Material3d::pbr(Color::Rgba(Rgba::new(180, 180, 186, 255)));
    };
    let shading = match m.shading.as_deref() {
        Some("toon") => Shading3d::Toon,
        Some("unlit") => Shading3d::Unlit,
        _ => Shading3d::Pbr,
    };
    Material3d {
        shading,
        metallic: m.metallic,
        roughness: m.roughness,
        double_sided: m.double_sided,
        ..Material3d::pbr(Color::Rgba(to_rgba(m.base_color)))
    }
}

fn to_primitive(shape: PrimitiveKind) -> Primitive3d {
    match shape {
        PrimitiveKind::Box => Primitive3d::Box,
        PrimitiveKind::Sphere => Primitive3d::Sphere,
        PrimitiveKind::Capsule => Primitive3d::Capsule {
            half_height: Fx::ratio(1, 2),
            radius: Fx::ratio(1, 2),
        },
        PrimitiveKind::Cylinder => Primitive3d::Cylinder,
        PrimitiveKind::Cone => Primitive3d::Cone,
        PrimitiveKind::Ramp => Primitive3d::Ramp,
        PrimitiveKind::Plane => Primitive3d::Plane,
    }
}

fn eff_scale(base: Vec3Fx, size: Option<[crate::format::DecimalFx; 3]>) -> Vec3Fx {
    match size {
        Some([x, y, z]) => Vec3Fx::new(
            base.x.mul_sat(x.0),
            base.y.mul_sat(y.0),
            base.z.mul_sat(z.0),
        ),
        None => base,
    }
}

impl Scene3d {
    /// Appends renderable primitive and light nodes into `out` with deterministic `Node3dId.0` draw IDs.
    pub fn draw(&self, out: &mut DrawList3d) {
        for id in self.ids() {
            let Some((pos, rot, scale)) = self.world_pose(id) else {
                continue;
            };
            let Some(meta) = self.meta(id) else {
                continue;
            };
            let mat = to_material(meta.material.as_ref());
            match &meta.payload {
                Some(NodePayload::Primitive { shape, size }) => {
                    out.push(
                        id.0,
                        DrawItem3d::Primitive {
                            pose: Pose3d { pos, rot },
                            scale: eff_scale(scale, *size),
                            shape: to_primitive(*shape),
                            material: mat,
                            cast_shadows: true,
                        },
                    );
                }
                Some(NodePayload::Light {
                    light,
                    color,
                    intensity,
                    shadows,
                }) => {
                    let kind = match *light {
                        LightKindDoc::Directional => Light3dKind::Directional {
                            direction: rot.rotate(Vec3Fx::NEG_Z),
                        },
                        LightKindDoc::Point { range } => Light3dKind::Point {
                            pos,
                            range: range.0,
                        },
                        LightKindDoc::Spot { range, angle_deg } => Light3dKind::Spot {
                            pos,
                            direction: rot.rotate(Vec3Fx::NEG_Z),
                            range: range.0,
                            inner_cone: Angle::from_degrees(15),
                            outer_cone: Angle::from_degrees(
                                (angle_deg.0.raw() >> 16).clamp(15, 89),
                            ),
                        },
                    };
                    out.push(
                        id.0,
                        DrawItem3d::Light {
                            kind,
                            color: Color::Rgba(to_rgba(*color)),
                            intensity: intensity.0,
                            shadows: *shadows,
                        },
                    );
                }
                _ => {}
            }
        }
    }

    /// Populates `out` with colliders (`Aabb3`) and named `Landmark3d`s for agent `spatial_check`.
    pub fn describe_spatial(&self, out: &mut SpatialWorld3d) {
        for id in self.ids() {
            let Some((pos, rot, scale)) = self.world_pose(id) else {
                continue;
            };
            let Some(node) = self.node(id) else {
                continue;
            };
            let Some(meta) = self.meta(id) else {
                continue;
            };
            if matches!(meta.payload, Some(NodePayload::Landmark)) {
                out.push_landmark(node.name.clone(), pos, rot);
            }
            let role = match meta.collider {
                Some(ColliderKindDoc::Static) => ColliderRole3d::Static,
                Some(ColliderKindDoc::Dynamic) => ColliderRole3d::Dynamic,
                Some(ColliderKindDoc::Trigger) => ColliderRole3d::Trigger,
                Some(ColliderKindDoc::None) | None => continue,
            };
            let size = match meta.payload {
                Some(NodePayload::Primitive { size, .. }) => size,
                _ => None,
            };
            let half = eff_scale(scale, size).scale(Fx::ratio(1, 2));
            let center = WorldPos3::ORIGIN.delta_to(pos);
            let aabb = Aabb3::from_center_half_extents(Vec3Fx::ZERO, half)
                .transformed_bounds(Affine3::from_trs(center, rot, Vec3Fx::ONE));
            out.push_aabb(id.0, role, aabb);
        }
    }

    /// Returns `(node_name, Camera3d)` pairs for every `CameraBookmark` node.
    pub fn camera_bookmarks(&self) -> Vec<(String, Camera3d)> {
        let mut out = Vec::new();
        for id in self.ids() {
            if let (Some(n), Some(meta), Some((eye, orientation, _))) =
                (self.node(id), self.meta(id), self.world_pose(id))
                && let Some(NodePayload::CameraBookmark { fov_deg }) = meta.payload
            {
                let fov = fov_deg.map_or(60, |d| (d.0.raw() >> 16).clamp(15, 130));
                let cam = Camera3d {
                    eye,
                    orientation,
                    projection: Projection3d::Perspective {
                        fov_y: Angle::from_degrees(fov),
                        near: Fx::ratio(1, 5),
                        far: Fx::from_int(120),
                    },
                    viewport: Viewport::FULL,
                };
                out.push((n.name.clone(), cam));
            }
        }
        out
    }
}
