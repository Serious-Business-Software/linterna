//! Hierarchical fixed-point 3D scene graph with cycle-safe reparenting and canonical hashing.

use fixed::{Affine3, QuatFx, Vec3Fx, WorldPos3};
use game::{Atlas, SpriteId, StateHasher, serde_quat, serde_vec3};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

/// Stable node handle inside a [`Scene3d`].
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
pub struct Node3dId(pub u32);

/// Local translation, orientation, and scale relative to a node's parent (or `Scene3d::origin`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Transform3d {
    #[serde(with = "serde_vec3")]
    #[schemars(with = "game::Vec3FxSchema")]
    pub pos: Vec3Fx,
    #[serde(with = "serde_quat")]
    #[schemars(with = "game::QuatFxSchema")]
    pub rot: QuatFx,
    #[serde(with = "serde_vec3")]
    #[schemars(with = "game::Vec3FxSchema")]
    pub scale: Vec3Fx,
}

impl Transform3d {
    pub const IDENTITY: Transform3d = Transform3d {
        pos: Vec3Fx::ZERO,
        rot: QuatFx::IDENTITY,
        scale: Vec3Fx::ONE,
    };

    pub fn to_affine(self) -> Affine3 {
        Affine3::from_trs(self.pos, self.rot, self.scale)
    }
}

impl Default for Transform3d {
    fn default() -> Self {
        Self::IDENTITY
    }
}

/// Errors produced by [`Scene3d`] graph operations.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum Scene3dError {
    #[error("unknown scene3d node id {0:?}")]
    UnknownNode(Node3dId),
    #[error("duplicate scene3d node name {0:?}")]
    DuplicateName(String),
    #[error("invalid scene3d node name {0:?}: must be non-empty and contain no '/' or '~'")]
    InvalidName(String),
    #[error("reparenting {node:?} under {parent:?} creates a cycle")]
    Cycle { node: Node3dId, parent: Node3dId },
    #[error("scene3d node id space exhausted")]
    Capacity,
    #[error("{0}")]
    Format(String),
}

/// One node in a [`Scene3d`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node3d {
    pub id: Node3dId,
    pub name: String,
    pub parent: Option<Node3dId>,
    pub children: Vec<Node3dId>,
    pub transform: Transform3d,
}

/// Runtime model metadata attached to a `Model` scene node via [`Scene3d::bind_models`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundModel3d {
    pub equipment_sets: Vec<assets3d::extract::EquipmentSet3d>,
    pub submesh_groups: Vec<u8>,
    pub equipment_mask: u64,
    pub colliders: Vec<assets3d::extract::ExtractedCollider3d>,
}

#[derive(Clone, Debug)]
struct BillboardAtlas(&'static Atlas, std::sync::Arc<game::draw::AtlasIndex>);

impl PartialEq for BillboardAtlas {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.0, other.0)
    }
}

impl Eq for BillboardAtlas {}

type WorldTrs = (Affine3, QuatFx, Vec3Fx);

#[derive(Clone, Debug)]
struct NodeRecord {
    node: Node3d,
    // Relative to the public origin, which can change independently.
    world: std::sync::OnceLock<WorldTrs>,
}

impl PartialEq for NodeRecord {
    fn eq(&self, other: &Self) -> bool {
        self.node == other.node
    }
}
impl Eq for NodeRecord {}

/// Deterministic hierarchical 3D scene rooted at a chunked world origin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scene3d {
    pub origin: WorldPos3,
    nodes: BTreeMap<Node3dId, NodeRecord>,
    by_name: BTreeMap<String, Node3dId>,
    meta: BTreeMap<Node3dId, crate::format::NodeMeta>,
    bound_models: BTreeMap<Node3dId, BoundModel3d>,
    billboard_atlas: Option<BillboardAtlas>,
    next_id: u32,
}

impl Default for Scene3d {
    fn default() -> Self {
        Self::new(WorldPos3::ORIGIN)
    }
}

impl Scene3d {
    pub fn new(origin: WorldPos3) -> Scene3d {
        Scene3d {
            origin: origin.rebase(),
            nodes: BTreeMap::new(),
            by_name: BTreeMap::new(),
            meta: BTreeMap::new(),
            bound_models: BTreeMap::new(),
            billboard_atlas: None,
            next_id: 0,
        }
    }

    /// Uses this atlas to resolve billboard sprite names at draw time. Pass `None` to clear it.
    /// The atlas supplies presentation only and is excluded from [the scene hash](Self::hash_into).
    pub fn set_billboard_atlas(&mut self, atlas: Option<&'static Atlas>) {
        self.billboard_atlas =
            atlas.map(|a| BillboardAtlas(a, std::sync::Arc::new(game::draw::AtlasIndex::new(a))));
    }

    pub(crate) fn billboard_sprite(&self, name: &str) -> Option<SpriteId> {
        self.billboard_atlas.as_ref()?.1.sprite(name)
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
    pub fn node(&self, id: Node3dId) -> Option<&Node3d> {
        self.nodes.get(&id).map(|r| &r.node)
    }
    pub fn node_by_name(&self, name: &str) -> Option<Node3dId> {
        self.by_name.get(name).copied()
    }
    pub fn ids(&self) -> impl Iterator<Item = Node3dId> + '_ {
        self.nodes.keys().copied()
    }
    /// Same node order as ids(). set_meta only accepts live nodes and
    /// despawn_subtree removes their metadata together with each node.
    pub(crate) fn metadata(&self) -> impl Iterator<Item = (Node3dId, &crate::format::NodeMeta)> {
        self.meta.iter().map(|(&id, meta)| (id, meta))
    }

    pub fn meta(&self, id: Node3dId) -> Option<&crate::format::NodeMeta> {
        self.meta.get(&id)
    }
    pub fn bound_model(&self, id: Node3dId) -> Option<&BoundModel3d> {
        self.bound_models.get(&id)
    }
    pub(crate) fn set_bound_model(&mut self, id: Node3dId, bound: BoundModel3d) {
        if self.nodes.contains_key(&id) {
            self.bound_models.insert(id, bound);
        }
    }
    pub fn equipment_mask(&self, id: Node3dId) -> Option<u64> {
        self.bound_models.get(&id).map(|b| b.equipment_mask)
    }
    pub fn set_equipment_mask(&mut self, id: Node3dId, mask: u64) -> bool {
        let Some(b) = self.bound_models.get_mut(&id) else {
            return false;
        };
        b.equipment_mask = mask;
        true
    }
    pub fn set_equipment_set(&mut self, id: Node3dId, set_id: &str, enabled: bool) -> bool {
        let Some(b) = self.bound_models.get_mut(&id) else {
            return false;
        };
        let Some(group) = b
            .equipment_sets
            .iter()
            .find(|e| e.id == set_id)
            .map(|e| e.group)
        else {
            return false;
        };
        if group >= 64 {
            return false;
        }
        let bit = 1u64 << group;
        if enabled {
            b.equipment_mask |= bit;
        } else {
            b.equipment_mask &= !bit;
        }
        true
    }
    pub fn socket_node(&self, model_node: Node3dId, socket_name: &str) -> Option<Node3dId> {
        let node = self.node(model_node)?;
        let clean: String = socket_name
            .chars()
            .map(|c| if c == '/' || c == '~' { '_' } else { c })
            .collect();
        self.by_name.get(&format!("{}.{clean}", node.name)).copied()
    }
    pub fn set_meta(
        &mut self,
        id: Node3dId,
        meta: crate::format::NodeMeta,
    ) -> Result<(), Scene3dError> {
        if !self.nodes.contains_key(&id) {
            return Err(Scene3dError::UnknownNode(id));
        }
        self.meta.insert(id, meta);
        Ok(())
    }

    pub fn spawn(
        &mut self,
        name: impl Into<String>,
        t: Transform3d,
    ) -> Result<Node3dId, Scene3dError> {
        self.spawn_inner(None, name.into(), t)
    }

    pub fn spawn_child(
        &mut self,
        parent: Node3dId,
        name: impl Into<String>,
        t: Transform3d,
    ) -> Result<Node3dId, Scene3dError> {
        self.spawn_inner(Some(parent), name.into(), t)
    }

    fn spawn_inner(
        &mut self,
        parent: Option<Node3dId>,
        name: String,
        transform: Transform3d,
    ) -> Result<Node3dId, Scene3dError> {
        if let Some(p) = parent
            && !self.nodes.contains_key(&p)
        {
            return Err(Scene3dError::UnknownNode(p));
        }
        if name.is_empty() || name.contains('/') || name.contains('~') {
            return Err(Scene3dError::InvalidName(name));
        }
        if self.by_name.contains_key(&name) {
            return Err(Scene3dError::DuplicateName(name));
        }
        let raw = self.next_id;
        self.next_id = self.next_id.checked_add(1).ok_or(Scene3dError::Capacity)?;
        let id = Node3dId(raw);
        self.by_name.insert(name.clone(), id);
        let node = Node3d {
            id,
            name,
            parent,
            children: Vec::new(),
            transform,
        };
        self.nodes.insert(
            id,
            NodeRecord {
                node,
                world: Default::default(),
            },
        );
        if let Some(p) = parent.and_then(|p| self.nodes.get_mut(&p)) {
            p.node.children.push(id);
        }
        Ok(id)
    }

    pub fn set_transform(&mut self, id: Node3dId, t: Transform3d) -> Result<(), Scene3dError> {
        let record = self
            .nodes
            .get_mut(&id)
            .ok_or(Scene3dError::UnknownNode(id))?;
        if record.node.transform != t {
            record.node.transform = t;
            self.invalidate(id);
        }
        Ok(())
    }

    pub fn reparent(&mut self, id: Node3dId, parent: Option<Node3dId>) -> Result<(), Scene3dError> {
        let old_parent = self.node(id).ok_or(Scene3dError::UnknownNode(id))?.parent;
        if let Some(new_p) = parent {
            if !self.nodes.contains_key(&new_p) {
                return Err(Scene3dError::UnknownNode(new_p));
            }
            let mut cur = Some(new_p);
            while let Some(c) = cur {
                if c == id {
                    return Err(Scene3dError::Cycle {
                        node: id,
                        parent: new_p,
                    });
                }
                cur = self.node(c).and_then(|n| n.parent);
            }
        }
        if old_parent == parent {
            return Ok(());
        }
        if let Some(p) = old_parent.and_then(|p| self.nodes.get_mut(&p)) {
            p.node.children.retain(|&c| c != id);
        }
        if let Some(p) = parent.and_then(|p| self.nodes.get_mut(&p)) {
            p.node.children.push(id);
        }
        if let Some(node) = self.nodes.get_mut(&id) {
            node.node.parent = parent;
            self.invalidate(id);
        }
        Ok(())
    }

    pub fn despawn_subtree(&mut self, id: Node3dId) -> Result<usize, Scene3dError> {
        let parent = self.node(id).ok_or(Scene3dError::UnknownNode(id))?.parent;
        if let Some(p_node) = parent.and_then(|p| self.nodes.get_mut(&p)) {
            p_node.node.children.retain(|&c| c != id);
        }
        let (mut stack, mut removed) = (vec![id], 0usize);
        while let Some(cur) = stack.pop() {
            if let Some(NodeRecord { node, .. }) = self.nodes.remove(&cur) {
                self.by_name.remove(&node.name);
                self.meta.remove(&cur);
                self.bound_models.remove(&cur);
                stack.extend(node.children);
                removed += 1;
            }
        }
        Ok(removed)
    }

    // Ancestors are always cached before descendants. Stop at a cold
    // subtree so repeated edits before the next draw do not walk it again.
    fn invalidate(&mut self, id: Node3dId) {
        let mut pending = vec![id];
        while let Some(cur) = pending.pop() {
            if let Some(record) = self.nodes.get_mut(&cur)
                && record.world.take().is_some()
            {
                pending.extend(record.node.children.iter().copied());
            }
        }
    }

    fn world_trs(&self, id: Node3dId) -> Option<WorldTrs> {
        let mut pending = Vec::new();
        let mut current = Some(id);
        let mut acc = (Affine3::IDENTITY, QuatFx::IDENTITY, Vec3Fx::ONE);
        while let Some(cur) = current {
            let record = self.nodes.get(&cur)?;
            if let Some(&cached) = record.world.get() {
                acc = cached;
                break;
            }
            pending.push(record);
            current = record.node.parent;
        }
        for record in pending.into_iter().rev() {
            let n = &record.node;
            acc.0 = acc.0.then(n.transform.to_affine());
            acc.1 *= n.transform.rot;
            acc.2 = Vec3Fx::new(
                acc.2.x.mul_sat(n.transform.scale.x),
                acc.2.y.mul_sat(n.transform.scale.y),
                acc.2.z.mul_sat(n.transform.scale.z),
            );
            record.world.get_or_init(|| acc);
        }
        Some(acc)
    }

    /// World-space affine transform relative to `self.origin`.
    pub fn world_affine(&self, id: Node3dId) -> Option<Affine3> {
        self.world_trs(id).map(|(a, _, _)| a)
    }

    /// World-space chunked position, orientation, and scale for node `id`.
    pub fn world_pose(&self, id: Node3dId) -> Option<(WorldPos3, QuatFx, Vec3Fx)> {
        self.world_trs(id)
            .map(|(a, r, s)| (self.origin.offset(a.translation), r, s))
    }

    #[cfg(feature = "skel3d")]
    pub fn attach_to_socket(
        &mut self,
        child: Node3dId,
        model_node: Node3dId,
        skel: &skel3d::Skeleton3d,
        rig: &skel3d::SkeletonData3d,
        socket_name: &str,
    ) -> Result<bool, Scene3dError> {
        if !self.nodes.contains_key(&child) {
            return Err(Scene3dError::UnknownNode(child));
        }
        if !self.nodes.contains_key(&model_node) {
            return Err(Scene3dError::UnknownNode(model_node));
        }
        let identity = game::d3::Pose3d {
            pos: WorldPos3::ORIGIN,
            rot: QuatFx::IDENTITY,
        };
        let Some(local_sock) = skel.socket_world_pose(rig, identity, socket_name) else {
            return Ok(false);
        };
        self.reparent(child, Some(model_node))?;
        let raw = WorldPos3::ORIGIN.delta_raw(local_sock.pos);
        let local_pos = Vec3Fx::new(
            fixed::Fx(raw[0].clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32),
            fixed::Fx(raw[1].clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32),
            fixed::Fx(raw[2].clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32),
        );
        let scale = self.nodes[&child].node.transform.scale;
        self.set_transform(
            child,
            Transform3d {
                pos: local_pos,
                rot: local_sock.rot,
                scale,
            },
        )?;
        Ok(true)
    }

    /// Canonical deterministic hash across node names, parent relationships, and transforms.
    pub fn hash_into(&self, h: &mut StateHasher) {
        let ws = |h: &mut StateHasher, s: &str| {
            h.write_u32(s.len() as u32);
            s.bytes().for_each(|b| h.write_u32(u32::from(b)));
        };
        let wv =
            |h: &mut StateHasher, v: Vec3Fx| [v.x, v.y, v.z].iter().for_each(|&f| h.write_fx(f));
        let o = self.origin.rebase();
        o.chunk.iter().for_each(|&c| h.write_i32(c));
        o.local.iter().for_each(|&l| h.write_fx(l));
        h.write_u32(self.by_name.len() as u32);
        for (name, &id) in &self.by_name {
            ws(h, name);
            let node = &self.nodes[&id].node;
            let p = node.parent.and_then(|p| self.node(p));
            ws(h, p.map_or("", |n| n.name.as_str()));
            wv(h, node.transform.pos);
            node.transform
                .rot
                .components_q30()
                .iter()
                .for_each(|&c| h.write_i32(c));
            wv(h, node.transform.scale);
            hash_meta(self.meta.get(&id), h, &ws);
            hash_bound(self.bound_models.get(&id), h, &ws, &wv);
        }
    }
}

fn hash_bound(
    bound: Option<&BoundModel3d>,
    h: &mut StateHasher,
    ws: &impl Fn(&mut StateHasher, &str),
    wv: &impl Fn(&mut StateHasher, Vec3Fx),
) {
    let Some(b) = bound else {
        h.write_u32(0);
        return;
    };
    h.write_u32(1);
    h.write_u32((b.equipment_mask & 0xFFFF_FFFF) as u32);
    h.write_u32((b.equipment_mask >> 32) as u32);
    h.write_u32(b.submesh_groups.len() as u32);
    b.submesh_groups
        .iter()
        .for_each(|&g| h.write_u32(u32::from(g)));
    h.write_u32(b.colliders.len() as u32);
    for c in &b.colliders {
        ws(h, &c.name);
        h.write_u32(c.kind as u32);
        wv(h, c.aabb.min);
        wv(h, c.aabb.max);
    }
}

fn hash_meta(
    meta: Option<&crate::format::NodeMeta>,
    h: &mut StateHasher,
    ws: &impl Fn(&mut StateHasher, &str),
) {
    use crate::format::{LightKindDoc as L, NodePayload as P};
    let Some(m) = meta else {
        h.write_u32(0);
        return;
    };
    h.write_u32(1);
    match &m.payload {
        None => h.write_u32(0),
        Some(P::Primitive { shape, size }) => {
            h.write_u32(1);
            h.write_u32(*shape as u32);
            h.write_u32(u32::from(size.is_some()));
            if let Some(sz) = size {
                sz.iter().for_each(|d| h.write_fx(d.0));
            }
        }
        Some(P::Billboard { sprite, size }) => {
            h.write_u32(2);
            ws(h, sprite);
            h.write_u32(u32::from(size.is_some()));
            if let Some(sz) = size {
                sz.iter().for_each(|d| h.write_fx(d.0));
            }
        }
        Some(P::Model { id }) => {
            h.write_u32(3);
            ws(h, id);
        }
        Some(P::Light {
            light,
            color,
            intensity,
            shadows,
        }) => {
            h.write_u32(4);
            match *light {
                L::Directional => h.write_u32(0),
                L::Point { range } => {
                    h.write_u32(1);
                    h.write_fx(range.0);
                }
                L::Spot { range, angle_deg } => {
                    h.write_u32(2);
                    h.write_fx(range.0);
                    h.write_fx(angle_deg.0);
                }
            }
            color.iter().for_each(|&b| h.write_u32(u32::from(b)));
            h.write_fx(intensity.0);
            h.write_u32(u32::from(*shadows));
        }
        Some(P::CameraBookmark { fov_deg }) => {
            h.write_u32(5);
            h.write_u32(u32::from(fov_deg.is_some()));
            if let Some(f) = fov_deg {
                h.write_fx(f.0);
            }
        }
        Some(P::Landmark) => h.write_u32(6),
        Some(P::PrefabRef { path, overrides }) => {
            h.write_u32(7);
            ws(h, path);
            h.write_u32(overrides.len() as u32);
            for (k, v) in overrides {
                ws(h, k);
                ws(h, &v.to_string());
            }
        }
        Some(P::SplatCloud {
            id,
            tint,
            cast_shadows,
        }) => {
            h.write_u32(8);
            ws(h, id);
            h.write_u32(u32::from(tint.is_some()));
            if let Some(tint) = tint {
                tint.iter()
                    .for_each(|&channel| h.write_u32(u32::from(channel)));
            }
            h.write_u32(u32::from(*cast_shadows));
        }
    }
    match &m.material {
        None => h.write_u32(0),
        Some(mat) => {
            h.write_u32(1);
            mat.base_color
                .iter()
                .for_each(|&b| h.write_u32(u32::from(b)));
            h.write_u32(u32::from(mat.metallic));
            h.write_u32(u32::from(mat.roughness));
            ws(h, mat.shading.as_deref().unwrap_or(""));
            h.write_u32(u32::from(mat.double_sided));
        }
    }
    h.write_u32(m.collider.map_or(0, |c| 1 + c as u32));
}

#[test]
fn ordered_metadata_excludes_empty_and_removed_nodes() {
    let mut s = Scene3d::default();
    let ids = [0, 1, 2, 3].map(|i| s.spawn(i.to_string(), Transform3d::default()).unwrap());
    for i in [3, 0, 2] {
        s.set_meta(
            ids[i],
            crate::NodeMeta {
                payload: Some(crate::NodePayload::Landmark),
                collider: None,
                material: None,
            },
        )
        .unwrap();
    }
    s.despawn_subtree(ids[2]).unwrap();
    let keys: Vec<_> = s.metadata().map(|(id, _)| id).collect();
    assert_eq!(keys, [ids[0], ids[3]]);
}
