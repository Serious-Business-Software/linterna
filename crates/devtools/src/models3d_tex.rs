//! Offline portable texture specialization and mipmap chain cooking for `L3D2`.

use assets3d::l3d2_meta::{L3d2MaterialMeta, L3d2MipSlice, L3d2TexDesc};
use assets3d::l3d2_types::{MipKind, TexFormat};
use assets3d::material::DecodedTexture3d;
use assets3d::model::ModelAsset3d;
use game::d3::AlphaMode3d;

const ROLE_BASE_OPAQUE: u8 = 1 << 0;
const ROLE_BASE_ALPHA: u8 = 1 << 1;
const ROLE_EMISSIVE: u8 = 1 << 2;
const ROLE_NORMAL: u8 = 1 << 3;
const ROLE_MR: u8 = 1 << 4;
const ROLE_AO: u8 = 1 << 5;
const ROLE_COLOR_MASK: u8 = ROLE_BASE_OPAQUE | ROLE_BASE_ALPHA | ROLE_EMISSIVE;

fn srgb_to_linear(b: u8) -> f32 {
    let s = f32::from(b) / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb_u8(v: f32) -> u8 {
    let c = v.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0 + 0.5).clamp(0.0, 255.0) as u8
}

/// Downsamples an RGBA8 image by 2x using the specified mip filter semantics.
///
/// Mirrors `render::d3::models::half_size` so offline cooked mips match runtime mips.
pub(crate) fn half_size(src: &[u8], w: u32, h: u32, kind: MipKind) -> (u32, u32, Vec<u8>) {
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let mut dst = Vec::with_capacity((nw * nh * 4) as usize);
    let byte = |v: f32| (v * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
    for y in 0..nh {
        for x in 0..nw {
            let block = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| {
                let (cx, cy) = ((x * 2 + dx).min(w - 1), (y * 2 + dy).min(h - 1));
                let i = ((cy * w + cx) * 4) as usize;
                [src[i], src[i + 1], src[i + 2], src[i + 3]]
            });
            let alpha: u32 = block.iter().map(|t| u32::from(t[3])).sum();
            let mean = |c: usize| {
                let sum: u32 = block.iter().map(|t| u32::from(t[c])).sum();
                ((sum + 2) / 4) as u8
            };
            let rgb = match kind {
                MipKind::Linear => [0, 1, 2].map(mean),
                MipKind::Normal => {
                    let n = [0, 1, 2].map(|c| {
                        let sum: f32 = block.iter().map(|t| f32::from(t[c])).sum();
                        sum / 510.0 - 1.0
                    });
                    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                    if len > 1e-5 {
                        n.map(|v| byte(v / len * 0.5 + 0.5))
                    } else {
                        [128, 128, 255]
                    }
                }
                MipKind::Color | MipKind::CutOut => {
                    let weigh = kind == MipKind::CutOut && alpha > 0;
                    [0, 1, 2].map(|c| {
                        let part = |t: &[u8; 4]| {
                            let share = if weigh {
                                f32::from(t[3]) / alpha as f32
                            } else {
                                0.25
                            };
                            srgb_to_linear(t[c]) * share
                        };
                        linear_to_srgb_u8(block.iter().map(part).sum())
                    })
                }
            };
            dst.extend_from_slice(&[rgb[0], rgb[1], rgb[2], mean(3)]);
        }
    }
    (nw, nh, dst)
}

fn collect_roles(model: &ModelAsset3d) -> Vec<u8> {
    let mut roles = vec![0u8; model.textures.len()];
    let mut mark = |idx: Option<u32>, bit: u8| {
        if let Some(i) = idx.and_then(|v| roles.get_mut(v as usize)) {
            *i |= bit;
        }
    };
    for m in &model.materials {
        let base_bit = if m.alpha_mode == AlphaMode3d::Opaque {
            ROLE_BASE_OPAQUE
        } else {
            ROLE_BASE_ALPHA
        };
        mark(m.base_color_tex, base_bit);
        mark(m.emissive_tex, ROLE_EMISSIVE);
        mark(m.normal_tex, ROLE_NORMAL);
        mark(m.metallic_roughness_tex, ROLE_MR);
        mark(m.occlusion_tex, ROLE_AO);
    }
    roles
}

fn classify_image(roles: u8) -> (TexFormat, MipKind, bool) {
    match roles {
        ROLE_AO => (TexFormat::R8, MipKind::Linear, false),
        ROLE_NORMAL => (TexFormat::Rg8, MipKind::Normal, false),
        ROLE_MR => (TexFormat::Rg8, MipKind::Linear, true),
        r if r & ROLE_COLOR_MASK != 0 => {
            let kind = if r & ROLE_BASE_ALPHA != 0 {
                MipKind::CutOut
            } else {
                MipKind::Color
            };
            (TexFormat::Rgba8Srgb, kind, false)
        }
        _ => (TexFormat::Rgba8, MipKind::Linear, false),
    }
}

fn normalize_rgba(tex: &DecodedTexture3d) -> (u32, u32, Vec<u8>) {
    let w = tex.width.max(1);
    let h = tex.height.max(1);
    let need = (w as usize).saturating_mul(h as usize).saturating_mul(4);
    let rgba = if tex.rgba.len() == need && tex.width > 0 && tex.height > 0 {
        tex.rgba.clone()
    } else {
        let mut buf = vec![0u8; need];
        let copy = tex.rgba.len().min(need);
        buf[..copy].copy_from_slice(&tex.rgba[..copy]);
        buf
    };
    (w, h, rgba)
}

fn pack_mip(rgba: &[u8], format: TexFormat, mr_swizzle: bool, out: &mut Vec<u8>) {
    match format {
        TexFormat::R8 => out.extend(rgba.chunks_exact(4).map(|p| p[0])),
        TexFormat::Rg8 if mr_swizzle => {
            out.reserve((rgba.len() / 4) * 2);
            for p in rgba.chunks_exact(4) {
                out.extend_from_slice(&[p[1], p[2]]);
            }
        }
        TexFormat::Rg8 => {
            out.reserve((rgba.len() / 4) * 2);
            for p in rgba.chunks_exact(4) {
                out.extend_from_slice(&[p[0], p[1]]);
            }
        }
        _ => out.extend_from_slice(rgba),
    }
}

/// Specializes each image by material role, caps dimensions to `max_size`, and cooks full
/// 4-byte-aligned mip chains into a portable `TEXD` payload.
///
/// Images shared across `occlusion_tex` and `metallic_roughness_tex` (packed ORM) or across
/// incompatible roles stay a single unstripped `Rgba8` / `Rgba8Srgb` texture with
/// `normal_is_rg = false` and `mr_is_rg = false`.
pub fn cook_textures_portable(
    model: &ModelAsset3d,
    max_size: u32,
) -> (Vec<L3d2MaterialMeta>, Vec<L3d2TexDesc>, Vec<u8>) {
    let roles = collect_roles(model);
    let cap = max_size.clamp(1, u32::from(u16::MAX));
    let materials = model
        .materials
        .iter()
        .map(|m| L3d2MaterialMeta {
            mat: m.clone(),
            normal_is_rg: m
                .normal_tex
                .is_some_and(|i| roles.get(i as usize).copied() == Some(ROLE_NORMAL)),
            mr_is_rg: m
                .metallic_roughness_tex
                .is_some_and(|i| roles.get(i as usize).copied() == Some(ROLE_MR)),
        })
        .collect();

    let mut descs = Vec::with_capacity(model.textures.len());
    let mut texd = Vec::new();
    for (tex, &role) in model.textures.iter().zip(&roles) {
        let (format, mip_kind, mr_swizzle) = classify_image(role);
        let (mut w, mut h, mut cur) = normalize_rgba(tex);
        while w > cap || h > cap {
            (w, h, cur) = half_size(&cur, w, h, mip_kind);
        }
        let (base_w, base_h) = (w, h);
        let mip_count = base_w.max(base_h).ilog2() + 1;
        let mut mips = Vec::with_capacity(mip_count as usize);
        for level in 0..mip_count {
            while !texd.len().is_multiple_of(4) {
                texd.push(0);
            }
            let byte_offset = texd.len() as u32;
            pack_mip(&cur, format, mr_swizzle, &mut texd);
            let byte_len = (texd.len() as u32) - byte_offset;
            mips.push(L3d2MipSlice {
                byte_offset,
                byte_len,
                width: w as u16,
                height: h as u16,
            });
            if level + 1 < mip_count {
                (w, h, cur) = half_size(&cur, w, h, mip_kind);
            }
        }
        descs.push(L3d2TexDesc {
            width: base_w as u16,
            height: base_h as u16,
            format,
            mip_kind,
            mips,
        });
    }
    (materials, descs, texd)
}
