use crate::accessor::ParsedGlb;
use crate::schema::JsonDecimal;
use crate::wire::Asset3dError;
use fixed::Fx;
use game::Rgba;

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
        if !CORE_EXTS.contains(&req.as_str()) {
            return Err(Asset3dError::UnsupportedRequiredExtension(req.clone()));
        }
    }
    let mut diag = ImportDiagnostics::default();
    for used in &glb.root.extensions_used {
        if !CORE_EXTS.contains(&used.as_str()) {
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
