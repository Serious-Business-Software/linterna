use crate::accessor::ParsedGlb;
use crate::schema::{GlbTextureInfo, JsonDecimal};
use crate::subsurface::reads_all;
use crate::wire::Asset3dError;
use fixed::{Fx, Vec2Fx};
use game::Rgba;
use game::d3::AlphaMode3d;

const CORE_EXTS: [&str; 3] = [
    "KHR_materials_emissive_strength",
    "KHR_materials_unlit",
    "KHR_texture_transform",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedTexture3d {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PunctualLightAsset3d {
    pub name: String,
    pub kind: String,
    pub color: Rgba,
    pub intensity: Fx,
    pub range: Option<Fx>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportDiagnostics {
    pub degraded_extensions: Vec<String>,
    pub punctual_lights: Vec<PunctualLightAsset3d>,
    pub skipped_channels: Vec<String>,
}

pub(crate) fn unorm8(d: &JsonDecimal) -> Result<u8, Asset3dError> {
    Ok(d.to_scaled(255)?.clamp(0, 255) as u8)
}

fn decode_png(bytes: &[u8]) -> Result<DecodedTexture3d, Asset3dError> {
    let mut dec = png::Decoder::new(bytes);
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec
        .read_info()
        .map_err(|e| Asset3dError::InvalidTexture(e.to_string()))?;
    let info = reader.info();
    if info.width == 0 || info.height == 0 || info.width > 4096 || info.height > 4096 {
        return Err(Asset3dError::InvalidTexture(format!(
            "invalid dimensions {}x{}",
            info.width, info.height
        )));
    }
    let mut raw = vec![0u8; reader.output_buffer_size()];
    let out_info = reader
        .next_frame(&mut raw)
        .map_err(|e| Asset3dError::InvalidTexture(e.to_string()))?;
    let src = &raw[..out_info.buffer_size()];
    let rgba = match out_info.color_type {
        png::ColorType::Rgba => src.to_vec(),
        png::ColorType::Rgb => src
            .chunks_exact(3)
            .flat_map(|c| [c[0], c[1], c[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => src
            .chunks_exact(2)
            .flat_map(|c| [c[0], c[0], c[0], c[1]])
            .collect(),
        png::ColorType::Grayscale => src.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        _ => {
            return Err(Asset3dError::InvalidTexture(
                "unsupported PNG color type".to_owned(),
            ));
        }
    };
    Ok(DecodedTexture3d {
        width: out_info.width,
        height: out_info.height,
        rgba,
    })
}

pub fn extract_textures_and_diagnostics(
    glb: &ParsedGlb<'_>,
    strict_extensions: bool,
) -> Result<(Vec<DecodedTexture3d>, ImportDiagnostics), Asset3dError> {
    for req in &glb.root.extensions_required {
        if !CORE_EXTS.contains(&req.as_str()) && !reads_all(glb, req) {
            return Err(Asset3dError::UnsupportedRequiredExtension(req.clone()));
        }
    }
    let mut diag = ImportDiagnostics::default();
    for used in &glb.root.extensions_used {
        if !CORE_EXTS.contains(&used.as_str()) && !reads_all(glb, used) {
            if strict_extensions {
                return Err(Asset3dError::UnsupportedUsedExtension(used.clone()));
            }
            diag.degraded_extensions.push(used.clone());
        }
    }
    if let Some(lp) = glb
        .root
        .extensions
        .as_ref()
        .and_then(|e| e.lights_punctual.as_ref())
    {
        for (i, l) in lp.lights.iter().enumerate() {
            let color = match &l.color {
                Some(c) => Rgba::new(unorm8(&c[0])?, unorm8(&c[1])?, unorm8(&c[2])?, 255),
                None => Rgba::new(255, 255, 255, 255),
            };
            diag.punctual_lights.push(PunctualLightAsset3d {
                name: l.name.clone().unwrap_or_else(|| format!("light_{i}")),
                kind: l.kind.clone(),
                color,
                intensity: l
                    .intensity
                    .as_ref()
                    .map(|x| x.to_fx())
                    .transpose()?
                    .unwrap_or(Fx::ONE),
                range: l.range.as_ref().map(|x| x.to_fx()).transpose()?,
            });
        }
    }
    let mut textures = Vec::with_capacity(glb.root.images.len());
    for img in &glb.root.images {
        let bv_idx = img
            .buffer_view
            .ok_or_else(|| Asset3dError::InvalidTexture("external URI unsupported".to_owned()))?;
        let bv = glb
            .root
            .buffer_views
            .get(bv_idx as usize)
            .ok_or(Asset3dError::BufferBoundsOverflow)?;
        let s = bv.byte_offset as usize;
        textures.push(decode_png(&glb.bin[s..s + bv.byte_length as usize])?);
    }
    Ok((textures, diag))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UvTransform3d {
    pub offset: Vec2Fx,
    pub scale: Vec2Fx,
    pub rotation: Fx,
    pub tex_coord: u32,
}

impl Default for UvTransform3d {
    fn default() -> Self {
        Self {
            offset: Vec2Fx::ZERO,
            scale: Vec2Fx::new(Fx::ONE, Fx::ONE),
            rotation: Fx::ZERO,
            tex_coord: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaterialAsset3d {
    pub base_color: Rgba,
    pub metallic: u8,
    pub roughness: u8,
    pub emissive: Rgba,
    pub emissive_strength: Fx,
    pub alpha_mode: AlphaMode3d,
    pub double_sided: bool,
    pub unlit: bool,
    pub uv_transform: UvTransform3d,
    pub base_color_tex: Option<u32>,
    pub normal_tex: Option<u32>,
    pub metallic_roughness_tex: Option<u32>,
    pub occlusion_tex: Option<u32>,
    pub emissive_tex: Option<u32>,
}

fn tex_source(
    glb: &ParsedGlb<'_>,
    info: Option<&GlbTextureInfo>,
) -> Result<Option<u32>, Asset3dError> {
    let Some(t) = info else { return Ok(None) };
    let tex = glb
        .root
        .textures
        .get(t.index as usize)
        .ok_or(Asset3dError::IndexOutOfBounds)?;
    let Some(src) = tex.source else {
        return Ok(None);
    };
    if src as usize >= glb.root.images.len() {
        return Err(Asset3dError::IndexOutOfBounds);
    }
    Ok(Some(src))
}

fn parse_uv(info: Option<&GlbTextureInfo>) -> Result<UvTransform3d, Asset3dError> {
    let Some(t) = info else {
        return Ok(UvTransform3d::default());
    };
    let Some(xt) = t
        .extensions
        .as_ref()
        .and_then(|e| e.texture_transform.as_ref())
    else {
        return Ok(UvTransform3d {
            tex_coord: t.tex_coord,
            ..UvTransform3d::default()
        });
    };
    let offset = match &xt.offset {
        Some(v) => Vec2Fx::new(v[0].to_fx()?, v[1].to_fx()?),
        None => Vec2Fx::ZERO,
    };
    let scale = match &xt.scale {
        Some(v) => Vec2Fx::new(v[0].to_fx()?, v[1].to_fx()?),
        None => Vec2Fx::new(Fx::ONE, Fx::ONE),
    };
    let rotation = xt
        .rotation
        .as_ref()
        .map(|r| r.to_fx())
        .transpose()?
        .unwrap_or(Fx::ZERO);
    Ok(UvTransform3d {
        offset,
        scale,
        rotation,
        tex_coord: xt.tex_coord.unwrap_or(t.tex_coord),
    })
}

pub fn extract_materials(glb: &ParsedGlb<'_>) -> Result<Vec<MaterialAsset3d>, Asset3dError> {
    let mut mats = Vec::with_capacity(glb.root.materials.len());
    for m in &glb.root.materials {
        let pbr = m.pbr_metallic_roughness.as_ref();
        let base_color = match pbr.and_then(|p| p.base_color_factor.as_ref()) {
            Some(c) => Rgba::new(
                unorm8(&c[0])?,
                unorm8(&c[1])?,
                unorm8(&c[2])?,
                unorm8(&c[3])?,
            ),
            None => Rgba::new(255, 255, 255, 255),
        };
        let metallic = pbr
            .and_then(|p| p.metallic_factor.as_ref())
            .map(unorm8)
            .transpose()?
            .unwrap_or(255);
        let roughness = pbr
            .and_then(|p| p.roughness_factor.as_ref())
            .map(unorm8)
            .transpose()?
            .unwrap_or(255);
        let emissive = match &m.emissive_factor {
            Some(c) => Rgba::new(unorm8(&c[0])?, unorm8(&c[1])?, unorm8(&c[2])?, 255),
            None => Rgba::new(0, 0, 0, 255),
        };
        let emissive_strength = m
            .extensions
            .as_ref()
            .and_then(|e| e.emissive_strength.as_ref())
            .and_then(|s| s.emissive_strength.as_ref())
            .map(|x| x.to_fx())
            .transpose()?
            .unwrap_or(Fx::ONE);
        let alpha_mode = match m.alpha_mode.as_deref() {
            Some("MASK") => AlphaMode3d::Mask {
                cutoff: m
                    .alpha_cutoff
                    .as_ref()
                    .map(unorm8)
                    .transpose()?
                    .unwrap_or(128),
            },
            Some("BLEND") => AlphaMode3d::Blend,
            _ => AlphaMode3d::Opaque,
        };
        let base_info = pbr.and_then(|p| p.base_color_texture.as_ref());
        let uv_info = base_info.or(m.normal_texture.as_ref());
        mats.push(MaterialAsset3d {
            base_color,
            metallic,
            roughness,
            emissive,
            emissive_strength,
            alpha_mode,
            double_sided: m.double_sided,
            unlit: m
                .extensions
                .as_ref()
                .and_then(|e| e.unlit.as_ref())
                .is_some(),
            uv_transform: parse_uv(uv_info)?,
            base_color_tex: tex_source(glb, base_info)?,
            normal_tex: tex_source(glb, m.normal_texture.as_ref())?,
            metallic_roughness_tex: tex_source(
                glb,
                pbr.and_then(|p| p.metallic_roughness_texture.as_ref()),
            )?,
            occlusion_tex: tex_source(glb, m.occlusion_texture.as_ref())?,
            emissive_tex: tex_source(glb, m.emissive_texture.as_ref())?,
        });
    }
    Ok(mats)
}

pub fn extract_materials_and_diagnostics(
    glb: &ParsedGlb<'_>,
    strict_extensions: bool,
) -> Result<
    (
        Vec<MaterialAsset3d>,
        Vec<DecodedTexture3d>,
        ImportDiagnostics,
    ),
    Asset3dError,
> {
    let (textures, diag) = extract_textures_and_diagnostics(glb, strict_extensions)?;
    let mats = extract_materials(glb)?;
    Ok((mats, textures, diag))
}
