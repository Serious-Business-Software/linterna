use crate::accessor::ParsedGlb;
use crate::forward::{AuthoredForward, node_local_trs};
use crate::wire::Asset3dError;
use fixed::{Affine3, Fx, Ieee754Error, QuatFx, Vec3Fx, ieee754_u32_to_fx};
use std::collections::BTreeMap;

/// The most joints that one skin of a file can have, which is as many as a `u16` can number. It is there to refuse files
/// that are broken or made to do harm, before any room is made for what they claim.
pub const MAX_SKIN_JOINTS: usize = 65_536;

pub(crate) fn check_joint_count(count: usize) -> Result<(), Asset3dError> {
    if count > MAX_SKIN_JOINTS {
        return Err(Asset3dError::TooManyJoints { count });
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JointAsset3d {
    pub name: String,
    pub parent: Option<u16>,
    pub rest_pos: Vec3Fx,
    pub rest_rot: QuatFx,
    pub rest_scale: Vec3Fx,
    pub inverse_bind: Affine3,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkinBindAsset3d {
    pub name: String,
    pub joints: Vec<JointAsset3d>,
    pub root_transform: Affine3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RawInterp3d {
    Step,
    Linear,
    CubicSpline,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RawTrackKind3d {
    Translation(Vec<Vec3Fx>),
    Rotation(Vec<QuatFx>),
    Scale(Vec<Vec3Fx>),
    Weights { targets: u16, values: Vec<Fx> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RawTangentData3d {
    Vec3(Vec<Vec3Fx>),
    Quat4(Vec<[i32; 4]>),
    Weights(Vec<Fx>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawTangents3d {
    pub in_tangent: RawTangentData3d,
    pub out_tangent: RawTangentData3d,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawTrack3d {
    pub joint: u16,
    pub interp: RawInterp3d,
    pub times_us: Vec<u64>,
    pub values: RawTrackKind3d,
    pub tangents: Option<RawTangents3d>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawEvent3d {
    pub time_us: u64,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawClipAsset3d {
    pub name: String,
    pub duration_us: u64,
    pub tracks: Vec<RawTrack3d>,
    pub events: Vec<RawEvent3d>,
}

pub(crate) fn fx_word(w: u32) -> Result<Fx, Asset3dError> {
    ieee754_u32_to_fx(w).map_err(|e| match e {
        Ieee754Error::Nan | Ieee754Error::Infinite => Asset3dError::NonFiniteVertex,
        Ieee754Error::OutOfRange => Asset3dError::DecimalOutOfRange(format!("0x{w:08x}")),
    })
}

pub(crate) fn turn_scale(fwd: AuthoredForward, s: Vec3Fx) -> Vec3Fx {
    match fwd {
        AuthoredForward::PosZ | AuthoredForward::NegZ => s,
        AuthoredForward::PosX | AuthoredForward::NegX => Vec3Fx::new(s.z, s.y, s.x),
    }
}

pub(crate) fn conjugate_affine(fwd: AuthoredForward, a: Affine3) -> Affine3 {
    let q = fwd.turn_quat();
    let r = Affine3::from_trs(Vec3Fx::ZERO, q, Vec3Fx::ONE);
    let r_inv = Affine3::from_trs(Vec3Fx::ZERO, q.conjugate(), Vec3Fx::ONE);
    r.then(a).then(r_inv)
}

fn read_ibms(
    glb: &ParsedGlb<'_>,
    acc_idx: Option<u32>,
    count: usize,
    fwd: AuthoredForward,
) -> Result<Vec<Affine3>, Asset3dError> {
    let Some(idx) = acc_idx else {
        return Ok(vec![Affine3::IDENTITY; count]);
    };
    let acc = glb.accessor(idx)?;
    if acc.kind != "MAT4"
        || acc.component_type != 5126
        || (acc.count as usize) < count
        || acc.buffer_view.is_none()
    {
        return Err(Asset3dError::InvalidSkin(
            "inverseBindMatrices must be MAT4 FLOAT with bufferView",
        ));
    }
    let words = glb.read_f32_words(idx)?;
    let mut out = Vec::with_capacity(count);
    for m in words.chunks_exact(16).take(count) {
        let mut f = [Fx::ZERO; 16];
        for (dst, &src) in f.iter_mut().zip(m) {
            *dst = fx_word(src)?;
        }
        let aff = Affine3 {
            cols: [
                Vec3Fx::new(f[0], f[1], f[2]),
                Vec3Fx::new(f[4], f[5], f[6]),
                Vec3Fx::new(f[8], f[9], f[10]),
            ],
            translation: Vec3Fx::new(f[12], f[13], f[14]),
        };
        out.push(conjugate_affine(fwd, aff));
    }
    Ok(out)
}

pub fn extract_skins(
    glb: &ParsedGlb<'_>,
    forward: AuthoredForward,
) -> Result<Vec<SkinBindAsset3d>, Asset3dError> {
    let n = glb.root.nodes.len();
    let mut parent_of = vec![None; n];
    for (pi, node) in glb.root.nodes.iter().enumerate() {
        for &c in &node.children {
            parent_of[c as usize] = Some(pi as u32);
        }
    }
    let turn_q = forward.turn_quat();
    let turn_q_conj = turn_q.conjugate();
    let mut skins = Vec::with_capacity(glb.root.skins.len());
    for (si, sk) in glb.root.skins.iter().enumerate() {
        check_joint_count(sk.joints.len())?;
        let mut node_to_joint = BTreeMap::new();
        for (ji, &node_idx) in sk.joints.iter().enumerate() {
            if node_idx as usize >= n {
                return Err(Asset3dError::IndexOutOfBounds);
            }
            if node_to_joint.insert(node_idx, ji as u16).is_some() {
                return Err(Asset3dError::DuplicateJoint { node: node_idx });
            }
        }
        let ibms = read_ibms(glb, sk.inverse_bind_matrices, sk.joints.len(), forward)?;
        let mut root_transform = None;
        let mut joints = Vec::with_capacity(sk.joints.len());
        for (ji, &node_idx) in sk.joints.iter().enumerate() {
            let mut cur = parent_of[node_idx as usize];
            let mut parent = None;
            while let Some(p) = cur {
                if let Some(&pj) = node_to_joint.get(&p) {
                    parent = Some(pj);
                    break;
                }
                cur = parent_of[p as usize];
            }
            if parent.is_none() && root_transform.is_none() {
                let mut chain = Vec::new();
                let mut anc = parent_of[node_idx as usize];
                while let Some(p) = anc {
                    chain.push(p);
                    anc = parent_of[p as usize];
                }
                let mut wrap = Affine3::IDENTITY;
                for &a in chain.iter().rev() {
                    let (lt, lr, ls) = node_local_trs(&glb.root.nodes[a as usize])?;
                    wrap = wrap.then(Affine3::from_trs(lt, lr, ls));
                }
                root_transform = Some(conjugate_affine(forward, wrap));
            }
            let node = &glb.root.nodes[node_idx as usize];
            let (lt, lr, ls) = node_local_trs(node)?;
            joints.push(JointAsset3d {
                name: node.name.clone().unwrap_or_else(|| format!("joint_{ji}")),
                parent,
                rest_pos: forward.rotate_vec3(lt),
                rest_rot: turn_q.mul(lr).mul(turn_q_conj),
                rest_scale: turn_scale(forward, ls),
                inverse_bind: ibms[ji],
            });
        }
        skins.push(SkinBindAsset3d {
            name: sk.name.clone().unwrap_or_else(|| format!("skin_{si}")),
            joints,
            root_transform: root_transform.unwrap_or(Affine3::IDENTITY),
        });
    }
    Ok(skins)
}
