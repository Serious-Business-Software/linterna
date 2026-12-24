use assets3d::morph::MorphTargetAsset3d;
use assets3d::verts::L3dVertexWords;
use render_core::frame3d::BoneMat3x4;
use std::mem::size_of;

pub const SKIN_WGSL: &str = include_str!("skin.wgsl");
pub const MAX_SKIN_BONES: usize = 64;
pub const SKIN_STRIDE: u64 = (MAX_SKIN_BONES * 3 * 16) as u64;

const SKIN_VERT_ATTRS: [wgpu::VertexAttribute; 8] = wgpu::vertex_attr_array![
    0 => Float32x3,
    1 => Float32x3,
    2 => Float32x2,
    3 => Float32x4,
    4 => Unorm8x4,
    5 => Float32x2,
    6 => Uint8x4,
    7 => Unorm16x4,
];

pub fn skin_vertex_layout_3d() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: size_of::<L3dVertexWords>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &SKIN_VERT_ATTRS,
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SkinUniform3d {
    pub bones: [[f32; 4]; MAX_SKIN_BONES * 3],
}

impl Default for SkinUniform3d {
    fn default() -> Self {
        let mut out = Self {
            bones: [[0.0; 4]; MAX_SKIN_BONES * 3],
        };
        for i in 0..MAX_SKIN_BONES {
            out.bones[i * 3][0] = 1.0;
            out.bones[i * 3 + 1][1] = 1.0;
            out.bones[i * 3 + 2][2] = 1.0;
        }
        out
    }
}

pub fn build_skin_uniform(palette: &[BoneMat3x4], bone_palette: &[u16]) -> SkinUniform3d {
    let mut out = SkinUniform3d::default();
    if bone_palette.is_empty() {
        for (slot, rows) in palette.iter().take(MAX_SKIN_BONES).enumerate() {
            out.bones[slot * 3..slot * 3 + 3].copy_from_slice(rows);
        }
        return out;
    }
    for (slot, &joint_idx) in bone_palette.iter().take(MAX_SKIN_BONES).enumerate() {
        if let Some(rows) = palette.get(usize::from(joint_idx)) {
            out.bones[slot * 3..slot * 3 + 3].copy_from_slice(rows);
        }
    }
    out
}

pub fn blend_morph_vertices(
    base: &[L3dVertexWords],
    targets: &[MorphTargetAsset3d],
    active: &[(u16, f32)],
) -> Vec<L3dVertexWords> {
    let mut out = base.to_vec();
    let mut any_applied = false;
    for &(ti, weight) in active {
        if weight.abs() <= 1e-6 {
            continue;
        }
        let Some(mt) = targets.get(usize::from(ti)) else {
            continue;
        };
        any_applied = true;
        for (vi, v) in out.iter_mut().enumerate() {
            if let Some(&d) = mt.pos_deltas.get(vi) {
                add_delta(&mut v.pos, d, weight);
            }
            if let Some(&d) = mt.normal_deltas.get(vi) {
                add_delta(&mut v.normal, d, weight);
            }
            if let Some(&d) = mt.tangent_deltas.get(vi) {
                add_delta(&mut v.tangent[..3], d, weight);
            }
        }
    }
    if any_applied {
        for v in &mut out {
            let n = v.normal.map(f32::from_bits);
            let nl = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if nl > 1e-6 {
                v.normal = [n[0] / nl, n[1] / nl, n[2] / nl].map(f32::to_bits);
            }
        }
    }
    out
}

fn add_delta(dst: &mut [u32], d: [u32; 3], w: f32) {
    for (p, dw) in dst.iter_mut().zip(d) {
        *p = (f32::from_bits(*p) + f32::from_bits(dw) * w).to_bits();
    }
}
