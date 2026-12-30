use crate::accessor::ParsedGlb;
use crate::animation::{RawClipAsset3d, SkinBindAsset3d};
use crate::clip::extract_skins_and_clips_with_diagnostics;
use crate::extract::{ModelSimData, extract_with_placements};
use crate::material::{
    DecodedTexture3d, ImportDiagnostics, MaterialAsset3d, extract_materials_and_diagnostics,
};
use crate::morph::extract_morph_targets;
use crate::pieces;
use crate::validate::parse_and_validate_glb;
use crate::verts::{SubmeshAsset3d, build_vertices};
use crate::wire::Asset3dError;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelAsset3d {
    pub fingerprint: [u8; 32],
    pub sim: ModelSimData,
    pub submeshes: Vec<SubmeshAsset3d>,
    pub materials: Vec<MaterialAsset3d>,
    pub textures: Vec<DecodedTexture3d>,
    pub skins: Vec<SkinBindAsset3d>,
    pub clips: Vec<RawClipAsset3d>,
}

fn is_collider(node: &crate::schema::GlbNode) -> bool {
    let has_ext = node
        .extras
        .as_ref()
        .and_then(|e| e.linterna.as_ref())
        .and_then(|l| l.collider.as_ref())
        .is_some();
    has_ext
        || node.name.as_deref().is_some_and(|n| {
            n.ends_with("-convex")
                || n.ends_with("-col")
                || n.ends_with("-trimesh")
                || n.ends_with("-trigger")
        })
}

/// Parents come before their children. A row of bones can be too long for calls within calls.
fn collect_nodes(glb: &ParsedGlb<'_>, root: u32, out: &mut Vec<u32>) {
    let mut next = vec![root];
    while let Some(ni) = next.pop() {
        out.push(ni);
        next.extend(glb.root.nodes[ni as usize].children.iter().rev());
    }
}

impl ModelAsset3d {
    pub fn from_glb_bytes(bytes: &[u8]) -> Result<(Self, ImportDiagnostics), Asset3dError> {
        Self::from_glb_bytes_with_options(bytes, false)
    }

    pub fn from_glb_bytes_with_options(
        bytes: &[u8],
        strict_extensions: bool,
    ) -> Result<(Self, ImportDiagnostics), Asset3dError> {
        let (model, diag, _) = Self::load(bytes, strict_extensions, false)?;
        Ok((model, diag))
    }

    /// Returns local geometry and one engine-space transform per drawable submesh
    /// for static packing. Animated, skinned or morphing assets return an empty list.
    pub fn from_glb_for_pack(
        bytes: &[u8],
        strict_extensions: bool,
    ) -> Result<(Self, ImportDiagnostics, Vec<fixed::Affine3>), Asset3dError> {
        Self::load(bytes, strict_extensions, true)
    }

    fn load(
        bytes: &[u8],
        strict_extensions: bool,
        packing: bool,
    ) -> Result<(Self, ImportDiagnostics, Vec<fixed::Affine3>), Asset3dError> {
        let glb = parse_and_validate_glb(bytes)?;
        let mut placements = Vec::new();
        let collect = packing && glb.root.animations.is_empty() && glb.root.skins.is_empty();
        let mut sim = extract_with_placements(&glb, collect.then_some(&mut placements))?;
        let fwd = sim.authored_forward;
        let (materials, textures, mut diag) =
            extract_materials_and_diagnostics(&glb, strict_extensions)?;
        let (skins, clips) = extract_skins_and_clips_with_diagnostics(&glb, fwd, &mut diag)?;
        let mut morph_map: BTreeMap<(u32, u32), _> = extract_morph_targets(&glb, fwd)?
            .into_iter()
            .map(|m| ((m.node_index, m.prim_index), (m.targets, m.default_weights)))
            .collect();

        if !morph_map.is_empty() {
            placements.clear();
        }
        let sc = glb.root.scene.unwrap_or(0) as usize;
        let roots: Vec<u32> = glb
            .root
            .scenes
            .get(sc)
            .map(|s| s.nodes.clone())
            .unwrap_or_else(|| {
                let mut is_ch = vec![false; glb.root.nodes.len()];
                for n in &glb.root.nodes {
                    for &c in &n.children {
                        is_ch[c as usize] = true;
                    }
                }
                (0..glb.root.nodes.len() as u32)
                    .filter(|&i| !is_ch[i as usize])
                    .collect()
            });
        let mut order = Vec::new();
        for r in roots {
            collect_nodes(&glb, r, &mut order);
        }

        let (mut submeshes, mut sub_i) = (Vec::new(), 0usize);
        for ni in order {
            let node = &glb.root.nodes[ni as usize];
            let Some(mi) = node.mesh.filter(|_| !is_collider(node)) else {
                continue;
            };
            let skin = node.skin.map(|s| s as u16);
            let joints = skin.map_or(0, |s| skins[usize::from(s)].joints.len());
            let palette: Vec<u16> = (0..joints).map(|j| j as u16).collect();
            for (pi, prim) in glb.root.meshes[mi as usize].primitives.iter().enumerate() {
                if prim.mode != 4 {
                    continue;
                }
                let (vertices, indices, wide) = build_vertices(&glb, prim, fwd, skin.is_some())?;
                let ex = prim.extras.as_ref();
                let name = ex
                    .and_then(|e| e.render_part_name.clone())
                    .or_else(|| node.name.clone())
                    .unwrap_or_else(|| format!("part_{sub_i}"));
                let (morph_targets, default_morph_weights) =
                    morph_map.remove(&(ni, pi as u32)).unwrap_or_default();
                let whole = SubmeshAsset3d {
                    name,
                    part_order: ex.and_then(|e| e.render_part_order),
                    group: sim.submesh_groups[sub_i],
                    material: prim.material.map(|m| m as u16),
                    skin,
                    bone_palette: palette.clone(),
                    vertices,
                    indices,
                    morph_targets,
                    default_morph_weights,
                };
                match wide {
                    Some(wide) => submeshes.extend(pieces::split(&whole, &wide, joints)?),
                    None => submeshes.push(whole),
                }
                sub_i += 1;
            }
        }
        if submeshes.len() > sub_i {
            sim.submesh_groups = submeshes.iter().map(|s| s.group).collect();
        }
        let fingerprint: [u8; 32] = Sha256::digest(bytes).into();
        Ok((
            Self {
                fingerprint,
                sim,
                submeshes,
                materials,
                textures,
                skins,
                clips,
            },
            diag,
            placements,
        ))
    }
}
