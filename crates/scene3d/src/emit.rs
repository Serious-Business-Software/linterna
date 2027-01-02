//! Emits `DrawList3d` visuals and `SpatialWorld3d` colliders/landmarks from a [`Scene3d`].

use crate::blob::scaled_blob;
use crate::format::{
    ColliderKindDoc, LightKindDoc, MaterialDoc, NodeMeta, NodePayload, PrimitiveKind,
};
use crate::{BoundModel3d, Node3dId, Scene3d, Transform3d};
use assets3d::L3dSimBundle;
use assets3d::extract::{ColliderTag3d, ModelSimData};
use assets3d::model::ModelAsset3d;
use fixed::{Aabb3, Affine3, Angle, Fx, Vec2Fx, Vec3Fx, WorldPos3};
use game::d3::{
    AlphaMode3d, BillboardMode, Camera3d, ColliderRole3d, DrawItem3d, DrawList3d, Light3dKind,
    Material3d, Mesh3dId, Pose3d, Primitive3d, Projection3d, Shading3d, SpatialWorld3d,
    SplatCloud3dId,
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

fn match_sim<'a, T>(
    id: &str,
    items: &'a [T],
    sim_of: impl Fn(&T) -> &ModelSimData,
) -> Option<&'a T> {
    if let Ok(idx) = id.parse::<usize>()
        && let Some(item) = items.get(idx)
    {
        return Some(item);
    }
    items
        .iter()
        .find(|item| {
            let sim = sim_of(item);
            sim.equipment_sets.iter().any(|e| e.id == id)
                || sim.sockets.iter().any(|s| s.name == id)
                || sim
                    .colliders
                    .iter()
                    .any(|c| c.name == id || c.name.starts_with(id))
        })
        .or_else(|| (items.len() == 1).then(|| &items[0]))
}

impl Scene3d {
    fn model_nodes(&self) -> Vec<(Node3dId, String, String)> {
        self.ids()
            .filter_map(|id| match self.meta(id)?.payload.as_ref()? {
                NodePayload::Model { id: mid } => {
                    Some((id, self.node(id)?.name.clone(), mid.clone()))
                }
                _ => None,
            })
            .collect()
    }

    /// Binds packed `.l3d`/`.glb` model simulation data onto `NodePayload::Model` nodes,
    /// spawning child `Socket3d` landmarks, populating `EquipmentSet3d` masks, and registering
    /// extracted `.glb` colliders for [`Self::describe_spatial`].
    pub fn bind_models(&mut self, models: &[ModelAsset3d]) {
        for (id, node_name, mid) in self.model_nodes() {
            if let Some(m) = match_sim(&mid, models, |m| &m.sim) {
                self.bind_node_sim(id, &node_name, &m.sim);
            }
        }
    }

    /// Binds packed `L3dSimBundle` simulation data onto `NodePayload::Model` nodes,
    /// spawning child `Socket3d` landmarks, populating `EquipmentSet3d` masks, and registering
    /// extracted `.glb` colliders for [`Self::describe_spatial`].
    pub fn bind_sim(&mut self, bundles: &[L3dSimBundle]) {
        for (id, node_name, mid) in self.model_nodes() {
            if let Some(b) = match_sim(&mid, bundles, |b| &b.sim) {
                self.bind_node_sim(id, &node_name, &b.sim);
            }
        }
    }

    /// Binds named `(model_id, &ModelAsset3d)` pairs onto matching `NodePayload::Model` nodes.
    pub fn bind_named_models(&mut self, models: &[(&str, &ModelAsset3d)]) {
        for (id, node_name, mid) in self.model_nodes() {
            if let Some((_, m)) = models.iter().find(|(name, _)| *name == mid) {
                self.bind_node_sim(id, &node_name, &m.sim);
            }
        }
    }

    /// Binds named `(model_id, &L3dSimBundle)` pairs onto matching `NodePayload::Model` nodes.
    pub fn bind_named_sim(&mut self, bundles: &[(&str, &L3dSimBundle)]) {
        for (id, node_name, mid) in self.model_nodes() {
            if let Some((_, b)) = bundles.iter().find(|(name, _)| *name == mid) {
                self.bind_node_sim(id, &node_name, &b.sim);
            }
        }
    }

    fn bind_node_sim(&mut self, id: Node3dId, node_name: &str, sim: &ModelSimData) {
        let mut mask = 1u64;
        for es in &sim.equipment_sets {
            if es.group < 64 {
                mask |= 1u64 << es.group;
            }
        }
        for sock in &sim.sockets {
            let clean: String = sock
                .name
                .chars()
                .map(|c| if c == '/' || c == '~' { '_' } else { c })
                .collect();
            let child_name = format!("{node_name}.{clean}");
            if self.node_by_name(&child_name).is_none()
                && let Ok(sid) = self.spawn_child(
                    id,
                    child_name,
                    Transform3d {
                        pos: sock.local_pos,
                        rot: sock.local_rot,
                        scale: Vec3Fx::ONE,
                    },
                )
            {
                let _ = self.set_meta(
                    sid,
                    NodeMeta {
                        payload: Some(NodePayload::Landmark),
                        material: None,
                        collider: None,
                    },
                );
            }
        }
        self.set_bound_model(
            id,
            BoundModel3d {
                equipment_sets: sim.equipment_sets.clone(),
                submesh_groups: sim.submesh_groups.clone(),
                equipment_mask: mask,
                colliders: sim.colliders.clone(),
            },
        );
    }

    /// Emits primitives, lights and billboards via [`Self::draw`] and resolves `Model` nodes into [`DrawItem3d::Mesh`] items.
    pub fn draw_models(&self, out: &mut DrawList3d, lookup: impl Fn(&str) -> Option<Mesh3dId>) {
        self.draw(out);
        for id in self.ids() {
            let Some(meta) = self.meta(id) else {
                continue;
            };
            let Some(NodePayload::Model { id: model_id }) = &meta.payload else {
                continue;
            };
            let Some(mesh) = lookup(model_id) else {
                continue;
            };
            let Some((pos, rot, scale)) = self.world_pose(id) else {
                continue;
            };
            let material_override = meta.material.as_ref().map(|m| to_material(Some(m)));
            let bound = self.bound_model(id);
            let all_active = bound.is_none_or(|b| {
                b.submesh_groups
                    .iter()
                    .all(|&g| g < 64 && (b.equipment_mask & (1u64 << g)) != 0)
            });
            if all_active {
                out.push(
                    id.0,
                    DrawItem3d::Mesh {
                        pose: Pose3d { pos, rot },
                        scale,
                        mesh,
                        submesh: None,
                        material_override,
                        cast_shadows: true,
                    },
                );
            } else if let Some(b) = bound {
                for (si, &g) in b.submesh_groups.iter().enumerate() {
                    if g < 64 && (b.equipment_mask & (1u64 << g)) != 0 {
                        out.push(
                            id.0,
                            DrawItem3d::Mesh {
                                pose: Pose3d { pos, rot },
                                scale,
                                mesh,
                                submesh: u16::try_from(si).ok(),
                                material_override,
                                cast_shadows: true,
                            },
                        );
                    }
                }
            }
        }
    }

    /// Appends only packed splat clouds, using the node IDs and world poses.
    /// Call alongside [`Self::draw`] or [`Self::draw_models`] to include the rest of the scene.
    /// Nodes whose asset IDs do not resolve are skipped.
    pub fn draw_splats(
        &self,
        out: &mut DrawList3d,
        lookup: impl Fn(&str) -> Option<SplatCloud3dId>,
    ) {
        for id in self.ids() {
            let Some(NodePayload::SplatCloud {
                id: asset,
                tint,
                cast_shadows,
            }) = self.meta(id).and_then(|meta| meta.payload.as_ref())
            else {
                continue;
            };
            let Some(cloud) = lookup(asset) else {
                continue;
            };
            let Some((pos, rot, scale)) = self.world_pose(id) else {
                continue;
            };
            out.push(
                id.0,
                DrawItem3d::SplatCloud {
                    pose: Pose3d { pos, rot },
                    scale,
                    cloud,
                    tint: tint.map_or(Color::White, |rgba| Color::Rgba(to_rgba(rgba))),
                    cast_shadows: *cast_shadows,
                },
            );
        }
    }

    /// Appends primitive, light, billboard and blob nodes using `Node3dId.0` as draw IDs.
    /// A billboard draws if its sprite resolves in the atlas set by [Self::set_billboard_atlas].
    pub fn draw(&self, out: &mut DrawList3d) {
        for id in self.ids() {
            let Some(meta) = self.meta(id) else {
                continue;
            };
            if !matches!(
                meta.payload,
                Some(
                    NodePayload::Primitive { .. }
                        | NodePayload::Light { .. }
                        | NodePayload::Billboard { .. }
                        | NodePayload::Blob { .. }
                )
            ) {
                continue;
            }
            let Some((pos, rot, scale)) = self.world_pose(id) else {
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
                Some(NodePayload::Billboard { sprite, size }) => {
                    let Some(sprite) = self.billboard_sprite(sprite) else {
                        continue;
                    };
                    let [width, height] = size.map_or([Fx::ONE; 2], |size| size.map(|v| v.0));
                    let tint = meta
                        .material
                        .as_ref()
                        .map_or(Color::White, |m| Color::Rgba(to_rgba(m.base_color)));
                    out.push(
                        id.0,
                        DrawItem3d::Billboard {
                            pos,
                            size: Vec2Fx::new(scale.x.mul_sat(width), scale.y.mul_sat(height)),
                            mode: BillboardMode::CylindricalY,
                            sprite,
                            frame: 0,
                            tint,
                            alpha_mode: AlphaMode3d::Mask { cutoff: 128 },
                            cast_shadows: true,
                        },
                    );
                }
                Some(NodePayload::Blob {
                    blend,
                    parts,
                    cells,
                    cast_shadows,
                }) => {
                    let Some(scale) = self.blob_scale(id) else {
                        continue;
                    };
                    let Ok(blob) = scaled_blob(*blend, parts, scale, rot) else {
                        continue;
                    };
                    out.push(
                        id.0,
                        DrawItem3d::Blob {
                            pose: Pose3d { pos, rot },
                            blob,
                            colors: Vec::new(),
                            material: mat,
                            cells: *cells,
                            cast_shadows: *cast_shadows,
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
            let Some(node) = self.node(id) else {
                continue;
            };
            let Some(meta) = self.meta(id) else {
                continue;
            };
            let Some((pos, rot, scale)) = self.world_pose(id) else {
                continue;
            };
            if matches!(meta.payload, Some(NodePayload::Landmark)) {
                out.push_landmark(node.name.clone(), pos, rot);
            }
            let center = WorldPos3::ORIGIN.delta_to(pos);
            if meta.collider != Some(ColliderKindDoc::None)
                && let Some(bound) = self.bound_model(id).filter(|b| !b.colliders.is_empty())
            {
                let xf = Affine3::from_trs(center, rot, scale);
                for col in &bound.colliders {
                    let role = if col.kind == ColliderTag3d::Trigger
                        || meta.collider == Some(ColliderKindDoc::Trigger)
                    {
                        ColliderRole3d::Trigger
                    } else if meta.collider == Some(ColliderKindDoc::Dynamic) {
                        ColliderRole3d::Dynamic
                    } else {
                        ColliderRole3d::Static
                    };
                    out.push_aabb(id.0, role, col.aabb.transformed_bounds(xf));
                }
                continue;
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
            let aabb = Aabb3::from_center_half_extents(Vec3Fx::ZERO, half)
                .transformed_bounds(Affine3::from_trs(center, rot, Vec3Fx::ONE));
            out.push_aabb(id.0, role, aabb);
        }
    }

    /// Returns `(node_name, Camera3d)` pairs for every `CameraBookmark` node.
    pub fn camera_bookmarks(&self) -> Vec<(String, Camera3d)> {
        let mut out = Vec::new();
        for id in self.ids() {
            if let Some(NodePayload::CameraBookmark { fov_deg }) =
                self.meta(id).and_then(|m| m.payload.as_ref())
                && let Some(n) = self.node(id)
                && let Some((eye, orientation, _)) = self.world_pose(id)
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
