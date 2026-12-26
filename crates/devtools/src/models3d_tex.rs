//! Offline portable texture specialization and mipmap chain cooking for `L3D2`.

use crate::tex_encode;
use assets3d::l3d2_meta::{L3d2MaterialMeta, L3d2MipSlice, L3d2TexDesc};
use assets3d::l3d2_types::{L3d2Profile, MipKind, TexFormat};
use assets3d::material::DecodedTexture3d;
use assets3d::model::ModelAsset3d;
use game::d3::AlphaMode3d;

const ROLE_BASE_OPAQUE: u8 = 1 << 0;
const ROLE_BASE_MASK: u8 = 1 << 1;
const ROLE_EMISSIVE: u8 = 1 << 2;
const ROLE_NORMAL: u8 = 1 << 3;
const ROLE_MR: u8 = 1 << 4;
const ROLE_AO: u8 = 1 << 5;
const ROLE_BASE_BLEND: u8 = 1 << 6;
const ROLE_COLOR_MASK: u8 = ROLE_BASE_OPAQUE | ROLE_BASE_MASK | ROLE_BASE_BLEND | ROLE_EMISSIVE;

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
        let base_bit = match m.alpha_mode {
            AlphaMode3d::Opaque => ROLE_BASE_OPAQUE,
            AlphaMode3d::Mask { .. } => ROLE_BASE_MASK,
            AlphaMode3d::Blend => ROLE_BASE_BLEND,
        };
        mark(m.base_color_tex, base_bit);
        mark(m.emissive_tex, ROLE_EMISSIVE);
        mark(m.normal_tex, ROLE_NORMAL);
        mark(m.metallic_roughness_tex, ROLE_MR);
        mark(m.occlusion_tex, ROLE_AO);
    }
    roles
}

fn classify_image(roles: u8, profile: L3d2Profile) -> (TexFormat, MipKind, bool, bool) {
    let pick = |p, b, e| match profile {
        L3d2Profile::Portable => p,
        L3d2Profile::DesktopBc => b,
        L3d2Profile::MobileEtc2 => e,
    };
    match roles {
        ROLE_AO => (
            pick(TexFormat::R8, TexFormat::Bc4, TexFormat::EacR11),
            MipKind::Linear,
            false,
            false,
        ),
        ROLE_NORMAL => (
            pick(TexFormat::Rg8, TexFormat::Bc5, TexFormat::EacRg11),
            MipKind::Normal,
            false,
            false,
        ),
        ROLE_MR => (
            pick(TexFormat::Rg8, TexFormat::Bc5, TexFormat::EacRg11),
            MipKind::Linear,
            true,
            false,
        ),
        r if r & ROLE_COLOR_MASK != 0 => {
            let (is_blend, is_mask) = (r & ROLE_BASE_BLEND != 0, r & ROLE_BASE_MASK != 0);
            let kind = if is_blend || is_mask {
                MipKind::CutOut
            } else {
                MipKind::Color
            };
            if r & !ROLE_COLOR_MASK != 0 {
                return (TexFormat::Rgba8Srgb, kind, false, false);
            }
            let (fmt, punch) = match (profile, is_blend, is_mask) {
                (L3d2Profile::Portable, _, _) => (TexFormat::Rgba8Srgb, false),
                (L3d2Profile::DesktopBc, true, _) => (TexFormat::Bc3Srgb, false),
                (L3d2Profile::DesktopBc, false, m) => (TexFormat::Bc1Srgb, m),
                (L3d2Profile::MobileEtc2, true, _) => (TexFormat::Etc2Rgba8Srgb, false),
                (L3d2Profile::MobileEtc2, false, true) => (TexFormat::Etc2Rgb8A1Srgb, true),
                (L3d2Profile::MobileEtc2, false, false) => (TexFormat::Etc2Rgb8Srgb, false),
            };
            (fmt, kind, false, punch)
        }
        _ => (TexFormat::Rgba8, MipKind::Linear, false, false),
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

fn pack_r(rgba: &[u8]) -> Vec<u8> {
    rgba.chunks_exact(4).map(|p| p[0]).collect()
}

fn pack_rg(rgba: &[u8], mr_swizzle: bool) -> Vec<u8> {
    let (a, b) = if mr_swizzle { (1, 2) } else { (0, 1) };
    rgba.chunks_exact(4).flat_map(|p| [p[a], p[b]]).collect()
}

fn pack_mip(
    rgba: &[u8],
    w: u32,
    h: u32,
    format: TexFormat,
    mr: bool,
    punch: bool,
    out: &mut Vec<u8>,
) {
    match format {
        TexFormat::R8 => out.extend(rgba.chunks_exact(4).map(|p| p[0])),
        TexFormat::Rg8 => out.extend_from_slice(&pack_rg(rgba, mr)),
        TexFormat::Bc1Srgb => {
            out.extend_from_slice(&tex_encode::encode_bc1_rgba(rgba, w, h, punch))
        }
        TexFormat::Bc3Srgb => out.extend_from_slice(&tex_encode::encode_bc3_rgba(rgba, w, h)),
        TexFormat::Bc4 => out.extend_from_slice(&tex_encode::encode_bc4_r(&pack_r(rgba), w, h)),
        TexFormat::Bc5 => {
            out.extend_from_slice(&tex_encode::encode_bc5_rg(&pack_rg(rgba, mr), w, h))
        }
        TexFormat::Etc2Rgb8Srgb => out.extend_from_slice(&tex_encode::encode_etc2_rgb8(rgba, w, h)),
        TexFormat::Etc2Rgb8A1Srgb => {
            out.extend_from_slice(&tex_encode::encode_etc2_rgb8a1(rgba, w, h))
        }
        TexFormat::Etc2Rgba8Srgb => {
            out.extend_from_slice(&tex_encode::encode_etc2_rgba8(rgba, w, h))
        }
        TexFormat::EacR11 => {
            out.extend_from_slice(&tex_encode::encode_eac_r11(&pack_r(rgba), w, h))
        }
        TexFormat::EacRg11 => {
            out.extend_from_slice(&tex_encode::encode_eac_rg11(&pack_rg(rgba, mr), w, h))
        }
        TexFormat::Rgba8Srgb | TexFormat::Rgba8 => out.extend_from_slice(rgba),
    }
}

/// Specializes each image by material role for `profile`, caps dimensions to `max_size`, and
/// cooks full 4-byte-aligned mip chains into a `TEXD` payload.
///
/// Images shared across `occlusion_tex` and `metallic_roughness_tex` (packed ORM) or across
/// incompatible roles stay a single unstripped `Rgba8` / `Rgba8Srgb` texture with
/// `normal_is_rg = false` and `mr_is_rg = false`.
pub fn cook_textures(
    model: &ModelAsset3d,
    profile: L3d2Profile,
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
        let (format, mip_kind, mr_swizzle, punch) = classify_image(role, profile);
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
            pack_mip(&cur, w, h, format, mr_swizzle, punch, &mut texd);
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

/// Portable-profile wrapper over [`cook_textures`].
pub fn cook_textures_portable(
    model: &ModelAsset3d,
    max_size: u32,
) -> (Vec<L3d2MaterialMeta>, Vec<L3d2TexDesc>, Vec<u8>) {
    cook_textures(model, L3d2Profile::Portable, max_size)
}
