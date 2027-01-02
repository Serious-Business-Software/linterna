//! Whatever was added to a scene, removed from it or changed, each list it gives holds its nodes in the order of
//! their ids. A plain list of nodes, kept beside the scene, says what must come out.

use assets3d::{
    AuthoredForward, ColliderTag3d, EquipmentSet3d, ExtractedCollider3d, L3dSimBundle,
    ModelSimData, Socket3d,
};
use fixed::{Aabb3, Affine3, Angle, Fx, QuatFx, Vec2Fx, Vec3Fx, WorldPos3, rand, rand_below};
use game::d3::*;
use game::render::Viewport;
use game::{Atlas, AtlasRect, AtlasSprite, Color, Rgba};
use scene3d::{
    ColliderKindDoc, DecimalFx, LightKindDoc, MaterialDoc, Node3dId, NodeMeta, NodePayload,
    PrimitiveKind, Scene3d, Transform3d,
};

static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &[AtlasRect::new(0, 0, 0, 12, 16)],
    sprites: &[AtlasSprite::new("tree", 0, 1)],
};
static MODELS: ModelPack = ModelPack { blobs: &[] };
static SPLATS: SplatPack = SplatPack {
    blobs: &[&[]],
    bounds: &[[[0; 3]; 2]],
};

/// A node of the plain list. Its place in the list is its id.
#[derive(Clone)]
struct Plain {
    name: String,
    parent: Option<usize>,
    alive: bool,
    meta: Option<NodeMeta>,
    /// Whether the model is bound, and whether its trim shows.
    trim: Option<bool>,
}

struct Pair {
    scene: Scene3d,
    plain: Vec<Plain>,
}

fn half() -> Aabb3 {
    Aabb3::from_center_half_extents(Vec3Fx::Y, Vec3Fx::splat(Fx::ratio(1, 2)))
}

fn bundle() -> L3dSimBundle {
    L3dSimBundle {
        sim_fingerprint: [7; 32],
        sim: ModelSimData {
            authored_forward: AuthoredForward::NegZ,
            bounds: half(),
            sockets: vec![Socket3d {
                name: "grip".into(),
                bone: None,
                local_pos: Vec3Fx::Y,
                local_rot: QuatFx::IDENTITY,
            }],
            equipment_sets: vec![EquipmentSet3d {
                id: "trim".into(),
                parts: Vec::new(),
                group: 1,
            }],
            submesh_groups: vec![0, 1],
            colliders: vec![ExtractedCollider3d {
                name: "body".into(),
                kind: ColliderTag3d::Convex,
                aabb: half(),
                hull_points: Vec::new(),
            }],
        },
        skins: Vec::new(),
        clips: Vec::new(),
        morph_count: 0,
        default_morph_weights: Vec::new(),
    }
}

/// Kind 0 to 3 are empty or do not draw, the others each have a list they belong to.
fn meta(kind: u32, n: u32) -> NodeMeta {
    let payload = match kind {
        0 | 1 => None,
        2 | 3 => Some(NodePayload::Landmark),
        4 | 5 => Some(NodePayload::Primitive {
            shape: PrimitiveKind::Box,
            size: n
                .is_multiple_of(2)
                .then(|| [1, 2, 3].map(|v| DecimalFx(Fx::from_int(v)))),
        }),
        6 => Some(NodePayload::Billboard {
            sprite: ["tree", "missing"][n as usize % 2].into(),
            size: None,
        }),
        7 => Some(NodePayload::Light {
            light: LightKindDoc::Directional,
            color: [n as u8, 2, 3, 255],
            intensity: DecimalFx(Fx::ONE),
            shadows: n.is_multiple_of(2),
        }),
        8 | 9 => Some(NodePayload::Model {
            id: ["hero", "unknown"][n as usize % 2].into(),
        }),
        10 => Some(NodePayload::SplatCloud {
            id: ["scan", "unknown"][n as usize % 2].into(),
            tint: None,
            cast_shadows: n.is_multiple_of(3),
        }),
        _ => Some(NodePayload::CameraBookmark { fov_deg: None }),
    };
    NodeMeta {
        payload,
        material: n.is_multiple_of(3).then_some(MaterialDoc {
            base_color: [n as u8, 9, 9, 255],
            metallic: 1,
            roughness: 2,
            shading: None,
            double_sided: false,
        }),
        collider: [
            None,
            Some(ColliderKindDoc::Static),
            Some(ColliderKindDoc::Dynamic),
            Some(ColliderKindDoc::Trigger),
            Some(ColliderKindDoc::None),
        ][n as usize % 5],
    }
}

impl Pair {
    fn add(&mut self, parent: Option<usize>, t: Transform3d) {
        let name = format!("n{}", self.plain.len());
        let id = match parent {
            Some(p) => self.scene.spawn_child(Node3dId(p as u32), &*name, t),
            None => self.scene.spawn(&*name, t),
        };
        assert_eq!(id.unwrap().0 as usize, self.plain.len());
        self.plain.push(Plain {
            name,
            parent,
            alive: true,
            meta: None,
            trim: None,
        });
    }

    fn remove(&mut self, id: usize) {
        self.scene.despawn_subtree(Node3dId(id as u32)).unwrap();
        self.plain[id].alive = false;
        // A parent may have a larger id than its child, so go on until nothing changes.
        loop {
            let orphan = (0..self.plain.len()).find(|&i| {
                self.plain[i].alive && self.plain[i].parent.is_some_and(|p| !self.plain[p].alive)
            });
            let Some(i) = orphan else { return };
            self.plain[i].alive = false;
        }
    }

    /// Binds every model. Each gets a landmark for its socket, which takes the next id.
    fn bind(&mut self) {
        self.scene.bind_sim(&[bundle()]);
        for id in 0..self.plain.len() {
            let n = self.plain[id].clone();
            let model = n.meta.and_then(|m| m.payload);
            if !n.alive || !matches!(model, Some(NodePayload::Model { .. })) {
                continue;
            }
            self.plain[id].trim = Some(true);
            let name = format!("{}.grip", n.name);
            if !self.plain.iter().any(|p| p.alive && p.name == name) {
                self.plain.push(Plain {
                    name,
                    parent: Some(id),
                    alive: true,
                    meta: Some(NodeMeta {
                        payload: Some(NodePayload::Landmark),
                        ..NodeMeta::default()
                    }),
                    trim: None,
                });
            }
        }
    }

    fn check(&self, at: &str) {
        let s = &self.scene;
        let (mut shapes, mut models) = (DrawList3d::new(), DrawList3d::new());
        let (mut splats, mut space) = (DrawList3d::new(), SpatialWorld3d::new());
        let mut cameras = Vec::new();
        let (mesh, cloud) = (
            Mesh3dId {
                pack: &MODELS,
                index: 0,
            },
            SplatCloud3dId {
                pack: &SPLATS,
                index: 0,
            },
        );
        let mut later = Vec::new();
        for (i, n) in self.plain.iter().enumerate() {
            let id = i as u32;
            assert_eq!(s.node(Node3dId(id)).is_some(), n.alive, "{at}");
            let Some(meta) = n.meta.as_ref().filter(|_| n.alive) else {
                continue;
            };
            let (pos, rot, scale) = s.world_pose(Node3dId(id)).unwrap();
            let pose = Pose3d { pos, rot };
            let paint = meta.material.as_ref().map(|m| {
                let [r, g, b, a] = m.base_color;
                Material3d {
                    metallic: 1,
                    roughness: 2,
                    ..Material3d::pbr(Color::Rgba(Rgba::new(r, g, b, a)))
                }
            });
            let grey = Material3d::pbr(Color::Rgba(Rgba::new(180, 180, 186, 255)));
            let mut size = scale;
            match &meta.payload {
                Some(NodePayload::Primitive { size: times, .. }) => {
                    if let Some([x, y, z]) = times {
                        size = Vec3Fx::new(
                            scale.x.mul_sat(x.0),
                            scale.y.mul_sat(y.0),
                            scale.z.mul_sat(z.0),
                        );
                    }
                    let item = DrawItem3d::Primitive {
                        pose,
                        scale: size,
                        shape: Primitive3d::Box,
                        material: paint.unwrap_or(grey),
                        cast_shadows: true,
                    };
                    shapes.push(id, item);
                }
                Some(NodePayload::Billboard { sprite, .. }) if sprite == "tree" => {
                    let item = DrawItem3d::Billboard {
                        pos,
                        size: Vec2Fx::new(scale.x, scale.y),
                        mode: BillboardMode::CylindricalY,
                        sprite: ATLAS.sprite("tree").unwrap(),
                        frame: 0,
                        tint: paint.map_or(Color::White, |m| m.base_color),
                        alpha_mode: AlphaMode3d::Mask { cutoff: 128 },
                        cast_shadows: true,
                    };
                    shapes.push(id, item);
                }
                Some(NodePayload::Light { color, shadows, .. }) => {
                    let [r, g, b, a] = *color;
                    let item = DrawItem3d::Light {
                        kind: Light3dKind::Directional {
                            direction: rot.rotate(Vec3Fx::NEG_Z),
                        },
                        color: Color::Rgba(Rgba::new(r, g, b, a)),
                        intensity: Fx::ONE,
                        shadows: *shadows,
                    };
                    shapes.push(id, item);
                }
                Some(NodePayload::Model { id: asset }) if asset == "hero" => {
                    let submesh = (n.trim == Some(false)).then_some(0);
                    later.push((
                        id,
                        DrawItem3d::Mesh {
                            pose,
                            scale,
                            mesh,
                            submesh,
                            material_override: paint,
                            cast_shadows: true,
                        },
                    ));
                }
                Some(NodePayload::SplatCloud {
                    id: asset,
                    cast_shadows,
                    ..
                }) if asset == "scan" => {
                    let item = DrawItem3d::SplatCloud {
                        pose,
                        scale,
                        cloud,
                        tint: Color::White,
                        cast_shadows: *cast_shadows,
                    };
                    splats.push(id, item);
                }
                Some(NodePayload::CameraBookmark { .. }) => cameras.push((
                    n.name.clone(),
                    Camera3d {
                        eye: pos,
                        orientation: rot,
                        projection: Projection3d::Perspective {
                            fov_y: Angle::from_degrees(60),
                            near: Fx::ratio(1, 5),
                            far: Fx::from_int(120),
                        },
                        viewport: Viewport::FULL,
                    },
                )),
                Some(NodePayload::Landmark) => space.push_landmark(n.name.clone(), pos, rot),
                _ => {}
            }
            let center = WorldPos3::ORIGIN.delta_to(pos);
            let bound = n.trim.is_some() && meta.collider != Some(ColliderKindDoc::None);
            let role = match meta.collider {
                Some(ColliderKindDoc::Dynamic) => ColliderRole3d::Dynamic,
                Some(ColliderKindDoc::Trigger) => ColliderRole3d::Trigger,
                Some(ColliderKindDoc::Static) => ColliderRole3d::Static,
                None if bound => ColliderRole3d::Static,
                _ => continue,
            };
            let aabb = if bound {
                half().transformed_bounds(Affine3::from_trs(center, rot, scale))
            } else {
                Aabb3::from_center_half_extents(Vec3Fx::ZERO, size.scale(Fx::ratio(1, 2)))
                    .transformed_bounds(Affine3::from_trs(center, rot, Vec3Fx::ONE))
            };
            space.push_aabb(id, role, aabb);
        }

        let mut out = DrawList3d::new();
        s.draw(&mut out);
        assert_eq!(out.items(), shapes.items(), "{at}: shapes");
        // Models come after all the others.
        s.draw(&mut models);
        for (id, item) in later {
            models.push(id, item);
        }
        let mut out = DrawList3d::new();
        s.draw_models(&mut out, |id| (id == "hero").then_some(mesh));
        assert_eq!(out.items(), models.items(), "{at}: models");
        let mut out = DrawList3d::new();
        s.draw_splats(&mut out, |id| (id == "scan").then_some(cloud));
        assert_eq!(out.items(), splats.items(), "{at}: splats");
        let mut out = SpatialWorld3d::new();
        s.describe_spatial(&mut out);
        assert_eq!(out, space, "{at}: space");
        assert_eq!(s.camera_bookmarks(), cameras, "{at}: cameras");
    }
}

fn place(seed: u32, n: u32) -> Transform3d {
    let f = |k| Fx(rand_below(rand(seed, n, k, 2), 20 << 16) as i32 - (10 << 16));
    Transform3d {
        pos: Vec3Fx::new(f(0), f(1), f(2)),
        rot: QuatFx::from_axis_angle(Vec3Fx::Y, Angle(rand(seed, n, 3, 2))),
        scale: Vec3Fx::new(Fx::ONE, Fx::from_int(2), Fx::ratio(3, 2)),
    }
}

#[test]
fn lists_hold_the_nodes_of_a_changing_scene_in_order() {
    let mut removed = 0;
    for seed in 0..30 {
        let mut p = Pair {
            scene: Scene3d::new(WorldPos3::from_units(Fx::from_int(900), Fx::ZERO, Fx::ONE)),
            plain: Vec::new(),
        };
        p.scene.set_billboard_atlas(Some(&ATLAS));
        p.check("empty");
        for step in 0..120 {
            let r = |k, n| rand_below(rand(seed, step, k, 1), n);
            let live: Vec<usize> = (0..p.plain.len()).filter(|&i| p.plain[i].alive).collect();
            let pick = |k| (!live.is_empty()).then(|| live[r(k, live.len() as u32) as usize]);
            match (r(0, 20), pick(1)) {
                (0..=6, parent) | (_, parent @ None) => {
                    p.add(parent.filter(|_| r(2, 2) == 0), place(seed, step));
                }
                // Mostly not in the order in which the nodes were added.
                (7..=14, Some(id)) => {
                    let m = meta(r(3, 12), r(4, 1000));
                    p.scene.set_meta(Node3dId(id as u32), m.clone()).unwrap();
                    p.plain[id].meta = Some(m);
                }
                (15, Some(id)) => {
                    let to = pick(5).filter(|_| r(6, 3) > 0);
                    let to_id = to.map(|t| Node3dId(t as u32));
                    if p.scene.reparent(Node3dId(id as u32), to_id).is_ok() {
                        p.plain[id].parent = to;
                    }
                }
                (16, Some(id)) => {
                    p.remove(id);
                    removed += 1;
                }
                (17, _) => p.bind(),
                (18, Some(id)) => {
                    let on = r(7, 2) == 0;
                    let known = p.scene.set_equipment_set(Node3dId(id as u32), "trim", on);
                    assert_eq!(known, p.plain[id].trim.is_some());
                    p.plain[id].trim = p.plain[id].trim.map(|_| on);
                }
                (_, Some(id)) => {
                    let t = place(seed, step);
                    p.scene.set_transform(Node3dId(id as u32), t).unwrap();
                }
            }
            p.check(&format!("scene {seed}, step {step}"));
        }
        let gone = Node3dId(p.plain.len() as u32);
        assert!(p.scene.set_meta(gone, meta(4, 0)).is_err());
        p.check("after a node that is not there");
    }
    assert!(removed > 50, "{removed}");
}
