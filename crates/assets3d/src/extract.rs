use crate::accessor::ParsedGlb;
use crate::forward::{AuthoredForward, node_local_trs, resolve_forward};
use crate::schema::GlbNode;
use crate::wire::Asset3dError;
use fixed::{Aabb3, Affine3, QuatFx, Vec3Fx};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColliderTag3d {
    Convex,
    TriMesh,
    Trigger,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Socket3d {
    pub name: String,
    pub bone: Option<u16>,
    pub local_pos: Vec3Fx,
    pub local_rot: QuatFx,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EquipmentSet3d {
    pub id: String,
    pub parts: Vec<String>,
    pub group: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtractedCollider3d {
    pub name: String,
    pub kind: ColliderTag3d,
    pub aabb: Aabb3,
    pub hull_points: Vec<Vec3Fx>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelSimData {
    pub authored_forward: AuthoredForward,
    pub bounds: Aabb3,
    pub sockets: Vec<Socket3d>,
    pub equipment_sets: Vec<EquipmentSet3d>,
    pub submesh_groups: Vec<u8>,
    pub colliders: Vec<ExtractedCollider3d>,
}

fn collider_tag(node: &GlbNode) -> Option<ColliderTag3d> {
    let explicit = node
        .extras
        .as_ref()
        .and_then(|e| e.linterna.as_ref())
        .and_then(|l| l.collider.as_deref());
    match explicit {
        Some("convex" | "box") => return Some(ColliderTag3d::Convex),
        Some("trimesh") => return Some(ColliderTag3d::TriMesh),
        Some("trigger") => return Some(ColliderTag3d::Trigger),
        Some(_) => return None,
        None => {}
    }
    let name = node.name.as_deref()?;
    if name.ends_with("-convex") {
        Some(ColliderTag3d::Convex)
    } else if name.ends_with("-col") || name.ends_with("-trimesh") {
        Some(ColliderTag3d::TriMesh)
    } else if name.ends_with("-trigger") {
        Some(ColliderTag3d::Trigger)
    } else {
        None
    }
}

struct ExtractAcc<'a, 'p> {
    placements: Option<&'p mut Vec<Affine3>>,
    glb: &'a ParsedGlb<'a>,
    fwd: AuthoredForward,
    turn_q: QuatFx,
    bounds: Option<Aabb3>,
    sockets: Vec<Socket3d>,
    equip_map: BTreeMap<String, u8>,
    equipment_sets: Vec<EquipmentSet3d>,
    submesh_groups: Vec<u8>,
    colliders: Vec<ExtractedCollider3d>,
}

impl<'a> ExtractAcc<'a, '_> {
    /// Takes in one node and gives where it is and how it is turned, for its children.
    fn visit(
        &mut self,
        idx: u32,
        (parent_a, parent_r): (Affine3, QuatFx),
    ) -> Result<(Affine3, QuatFx), Asset3dError> {
        let node = &self.glb.root.nodes[idx as usize];
        let (lt, lr, ls) = node_local_trs(node)?;
        let world_a = parent_a.then(Affine3::from_trs(lt, lr, ls));
        let world_r = parent_r.mul(lr);

        let lm = node
            .extras
            .as_ref()
            .and_then(|e| e.render_landmark.as_deref());
        let sock_name = lm
            .filter(|s| !s.is_empty())
            .or_else(|| lm.and(node.name.as_deref()))
            .or_else(|| node.name.as_deref().and_then(|n| n.strip_prefix("socket:")));
        if let Some(name) = sock_name {
            self.sockets.push(Socket3d {
                name: name.to_owned(),
                bone: None,
                local_pos: self.fwd.rotate_vec3(world_a.translation),
                local_rot: self.turn_q.mul(world_r).mul(self.turn_q.conjugate()),
            });
        }

        if let Some(mesh_idx) = node.mesh {
            let mesh = &self.glb.root.meshes[mesh_idx as usize];
            if let Some(tag) = collider_tag(node) {
                let mut pts = Vec::new();
                for prim in &mesh.primitives {
                    if let Some(&pos) = prim.attributes.get("POSITION") {
                        pts.extend(
                            self.glb
                                .read_vec3_fx(pos)?
                                .into_iter()
                                .map(|v| self.fwd.rotate_vec3(world_a.apply(v))),
                        );
                    }
                }
                if let Some(aabb) = Aabb3::from_points(&pts) {
                    let name = node
                        .name
                        .clone()
                        .unwrap_or_else(|| format!("collider_{idx}"));
                    self.colliders.push(ExtractedCollider3d {
                        name,
                        kind: tag,
                        aabb,
                        hull_points: pts,
                    });
                }
            } else {
                let group = if let Some(eq) = node
                    .extras
                    .as_ref()
                    .and_then(|e| e.render_equipment.as_ref())
                {
                    if let Some(&g) = self.equip_map.get(&eq.id) {
                        g
                    } else {
                        let count = self.equipment_sets.len() + 2;
                        if count > 64 {
                            return Err(Asset3dError::TooManyEquipmentGroups { count });
                        }
                        let g = (count - 1) as u8;
                        self.equip_map.insert(eq.id.clone(), g);
                        self.equipment_sets.push(EquipmentSet3d {
                            id: eq.id.clone(),
                            parts: eq.parts.clone(),
                            group: g,
                        });
                        g
                    }
                } else {
                    0
                };
                for prim in &mesh.primitives {
                    if prim.mode != 4 {
                        continue;
                    }
                    self.submesh_groups.push(group);
                    if let Some(out) = self.placements.as_mut() {
                        out.push(crate::animation::conjugate_affine(self.fwd, world_a));
                    }
                    if let Some(&pos) = prim.attributes.get("POSITION") {
                        let pts: Vec<_> = self
                            .glb
                            .read_vec3_fx(pos)?
                            .into_iter()
                            .map(|v| self.fwd.rotate_vec3(world_a.apply(v)))
                            .collect();
                        if let Some(b) = Aabb3::from_points(&pts) {
                            self.bounds = Some(self.bounds.map_or(b, |cur| cur.union(b)));
                        }
                    }
                }
            }
        }
        Ok((world_a, world_r))
    }
}

pub fn extract_model_sim(glb: &ParsedGlb<'_>) -> Result<ModelSimData, Asset3dError> {
    extract_with_placements(glb, None)
}

pub(crate) fn extract_with_placements(
    glb: &ParsedGlb<'_>,
    placements: Option<&mut Vec<Affine3>>,
) -> Result<ModelSimData, Asset3dError> {
    let fwd = resolve_forward(&glb.root)?;
    let mut acc = ExtractAcc {
        placements,
        glb,
        fwd,
        turn_q: fwd.turn_quat(),
        bounds: None,
        sockets: Vec::new(),
        equip_map: BTreeMap::new(),
        equipment_sets: Vec::new(),
        submesh_groups: Vec::new(),
        colliders: Vec::new(),
    };
    let sc = glb.root.scene.unwrap_or(0) as usize;
    let roots: Vec<u32> = if let Some(scene) = glb.root.scenes.get(sc) {
        scene.nodes.clone()
    } else {
        let mut is_child = vec![false; glb.root.nodes.len()];
        for n in &glb.root.nodes {
            for &c in &n.children {
                is_child[c as usize] = true;
            }
        }
        (0..glb.root.nodes.len() as u32)
            .filter(|&i| !is_child[i as usize])
            .collect()
    };
    let still = (Affine3::IDENTITY, QuatFx::IDENTITY);
    let mut next: Vec<_> = roots.into_iter().rev().map(|r| (r, still)).collect();
    while let Some((node, parent)) = next.pop() {
        let at = acc.visit(node, parent)?;
        let children = glb.root.nodes[node as usize].children.iter().rev();
        next.extend(children.map(|&c| (c, at)));
    }
    Ok(ModelSimData {
        authored_forward: fwd,
        bounds: acc.bounds.unwrap_or_default(),
        sockets: acc.sockets,
        equipment_sets: acc.equipment_sets,
        submesh_groups: acc.submesh_groups,
        colliders: acc.colliders,
    })
}
