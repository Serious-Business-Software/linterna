use crate::accessor::ParsedGlb;
use crate::forward::AuthoredForward;
use crate::wire::Asset3dError;
use fixed::{Fx, Ieee754Error, ieee754_u32_to_fx};
use std::collections::BTreeSet;

pub const MAX_MORPH_TARGETS: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MorphTargetAsset3d {
    pub name: String,
    pub pos_deltas: Vec<[u32; 3]>,
    pub normal_deltas: Vec<[u32; 3]>,
    pub tangent_deltas: Vec<[u32; 3]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeshMorphTargets3d {
    pub node_index: u32,
    pub mesh_index: u32,
    pub prim_index: u32,
    pub part_name: Option<String>,
    pub part_order: Option<u32>,
    pub targets: Vec<MorphTargetAsset3d>,
    pub default_weights: Vec<Fx>,
}

fn read_delta_vec3(
    glb: &ParsedGlb<'_>,
    acc_idx: Option<u32>,
    v_count: usize,
    fwd: AuthoredForward,
) -> Result<Vec<[u32; 3]>, Asset3dError> {
    let Some(idx) = acc_idx else {
        return Ok(vec![[0; 3]; v_count]);
    };
    let acc = glb.accessor(idx)?;
    if acc.kind != "VEC3" || acc.component_type != 5126 {
        return Err(Asset3dError::InvalidAccessor(
            "morph delta must be VEC3 FLOAT",
        ));
    }
    let words = glb.read_f32_words(idx)?;
    let mut out = Vec::with_capacity(v_count);
    for chunk in words.chunks_exact(3) {
        for &w in chunk {
            if matches!(
                ieee754_u32_to_fx(w),
                Err(Ieee754Error::Nan | Ieee754Error::Infinite)
            ) {
                return Err(Asset3dError::NonFiniteVertex);
            }
        }
        out.push(fwd.turn_f32_words([chunk[0], chunk[1], chunk[2]]));
    }
    Ok(out)
}

fn visit_morphs(
    glb: &ParsedGlb<'_>,
    node_idx: u32,
    fwd: AuthoredForward,
    all_names: &mut BTreeSet<String>,
    out: &mut Vec<MeshMorphTargets3d>,
) -> Result<(), Asset3dError> {
    let node = &glb.root.nodes[node_idx as usize];
    if let Some(mesh_idx) = node.mesh {
        let mesh = &glb.root.meshes[mesh_idx as usize];
        let mut order: Vec<(u32, usize)> = mesh
            .primitives
            .iter()
            .enumerate()
            .map(|(i, p)| {
                (
                    p.extras
                        .as_ref()
                        .and_then(|e| e.render_part_order)
                        .unwrap_or(u32::MAX),
                    i,
                )
            })
            .collect();
        order.sort_by_key(|&(ord, i)| (ord, i));

        let raw_weights = if !node.weights.is_empty() {
            &node.weights
        } else {
            &mesh.weights
        };
        let default_weights: Vec<Fx> = raw_weights
            .iter()
            .map(|w| w.to_fx())
            .collect::<Result<_, _>>()?;
        let names = mesh
            .extras
            .as_ref()
            .map(|e| &e.target_names[..])
            .unwrap_or(&[]);

        for (_, prim_idx) in order {
            let prim = &mesh.primitives[prim_idx];
            if prim.mode != 4 || prim.targets.is_empty() {
                continue;
            }
            if prim.targets.len() > MAX_MORPH_TARGETS {
                return Err(Asset3dError::TooManyMorphTargets {
                    count: prim.targets.len(),
                });
            }
            let &pos_acc = prim
                .attributes
                .get("POSITION")
                .ok_or(Asset3dError::InvalidAccessor("missing POSITION"))?;
            let vc = glb.accessor(pos_acc)?.count as usize;
            let mut targets = Vec::with_capacity(prim.targets.len());
            for (ti, map) in prim.targets.iter().enumerate() {
                let name = names
                    .get(ti)
                    .cloned()
                    .unwrap_or_else(|| format!("target_{ti}"));
                all_names.insert(name.clone());
                if all_names.len() > MAX_MORPH_TARGETS {
                    return Err(Asset3dError::TooManyMorphTargets {
                        count: all_names.len(),
                    });
                }
                targets.push(MorphTargetAsset3d {
                    name,
                    pos_deltas: read_delta_vec3(glb, map.get("POSITION").copied(), vc, fwd)?,
                    normal_deltas: read_delta_vec3(glb, map.get("NORMAL").copied(), vc, fwd)?,
                    tangent_deltas: read_delta_vec3(glb, map.get("TANGENT").copied(), vc, fwd)?,
                });
            }
            let ex = prim.extras.as_ref();
            out.push(MeshMorphTargets3d {
                node_index: node_idx,
                mesh_index: mesh_idx,
                prim_index: prim_idx as u32,
                part_name: ex.and_then(|e| e.render_part_name.clone()),
                part_order: ex.and_then(|e| e.render_part_order),
                targets,
                default_weights: default_weights.clone(),
            });
        }
    }
    Ok(())
}

pub fn extract_morph_targets(
    glb: &ParsedGlb<'_>,
    forward: AuthoredForward,
) -> Result<Vec<MeshMorphTargets3d>, Asset3dError> {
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
    let mut all_names = BTreeSet::new();
    let mut out = Vec::new();
    let mut next: Vec<u32> = roots.into_iter().rev().collect();
    while let Some(node) = next.pop() {
        visit_morphs(glb, node, forward, &mut all_names, &mut out)?;
        next.extend(glb.root.nodes[node as usize].children.iter().rev());
    }
    Ok(out)
}
