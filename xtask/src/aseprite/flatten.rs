//! Composites a file's visible layers into one RGBA image per frame, the way Aseprite renders them: cels in layer
//! order adjusted by their z-index, cel opacity times layer opacity, normal blending, integers only.

use super::{Ase, Cel, CelContent, Depth, LayerKind};
use crate::assets::Rgba;
use anyhow::{Result, bail};

/// Which of a file's layers to draw, by name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Layers {
    /// The layers visible in the file.
    #[default]
    Visible,
    /// Only these layers, visible in the file or not; a named group draws its visible layers.
    Only(Vec<String>),
    /// The visible layers but these (a guide or a reference sketch); a named group leaves out all of its layers.
    Hide(Vec<String>),
}

/// One canvas-sized RGBA image per frame of the visible layers, as [`flatten_layers`] with [`Layers::Visible`].
pub fn flatten(ase: &Ase) -> Result<Vec<Rgba>> {
    flatten_layers(ase, &Layers::Visible)
}

/// One canvas-sized RGBA image per frame of the `layers` picked. Fully transparent pixels are `[0, 0, 0, 0]`. A
/// shown layer with a blend mode other than normal is an error naming it, and so is a name no layer has.
pub fn flatten_layers(ase: &Ase, layers: &Layers) -> Result<Vec<Rgba>> {
    let shown = shown_layers(ase, layers)?;
    for (layer, &on) in ase.layers.iter().zip(&shown) {
        if on && layer.kind == LayerKind::Image && layer.blend_mode != 0 {
            bail!(
                "layer {:?} uses blend mode {}; only normal (0) is supported",
                layer.name,
                layer.blend_mode
            );
        }
    }
    let (w, h) = (u32::from(ase.width), u32::from(ase.height));
    let mut out = Vec::new();
    for frame in &ase.frames {
        let mut cels: Vec<&Cel> = frame
            .cels
            .iter()
            .filter(|c| shown.get(usize::from(c.layer)) == Some(&true))
            .collect();
        cels.sort_by_key(|c| (i32::from(c.layer) + i32::from(c.z_index), c.z_index));
        let mut img = Rgba::new(w, h);
        for cel in cels {
            draw(ase, &mut img, cel);
        }
        for p in img.px.chunks_mut(4) {
            if p[3] == 0 {
                p.copy_from_slice(&[0; 4]);
            }
        }
        out.push(img);
    }
    Ok(out)
}

/// Whether each layer is drawn. With [`Layers::Visible`] it and every group it is inside are visible; [`Layers::Hide`]
/// also leaves out the named layers and groups; with [`Layers::Only`] a named layer is drawn, and so is a visible
/// layer inside a named group.
fn shown_layers(ase: &Ase, layers: &Layers) -> Result<Vec<bool>> {
    let (Layers::Only(names) | Layers::Hide(names)) = layers else {
        return Ok(shown(ase, |_, visible, parent| visible && parent, true));
    };
    for name in names {
        if !ase.layers.iter().any(|l| &l.name == name) {
            let all: Vec<&str> = ase.layers.iter().map(|l| l.name.as_str()).collect();
            bail!("no layer {name:?}; the layers are {}", all.join(", "));
        }
    }
    let named = |name: &str| names.iter().any(|n| n == name);
    Ok(match layers {
        Layers::Only(_) => shown(
            ase,
            |name, visible, parent| named(name) || (visible && parent),
            false,
        ),
        _ => shown(
            ase,
            |name, visible, parent| visible && parent && !named(name),
            true,
        ),
    })
}

/// Each layer's `on(name, visible, parent)`, where `parent` is its group's (`top` outside any group).
fn shown(ase: &Ase, on: impl Fn(&str, bool, bool) -> bool, top: bool) -> Vec<bool> {
    let mut groups: Vec<bool> = Vec::new();
    ase.layers
        .iter()
        .map(|layer| {
            groups.truncate(usize::from(layer.child_level));
            let parent = groups.last().copied().unwrap_or(top);
            let on = on(&layer.name, layer.visible, parent);
            if layer.kind == LayerKind::Group {
                groups.push(on);
            }
            on
        })
        .collect()
}

fn draw(ase: &Ase, img: &mut Rgba, cel: &Cel) {
    // A linked cel shares the position, opacity and image of the cel it links to (validated by `parse`).
    let source = match cel.content {
        CelContent::Linked(f) => ase
            .frames
            .get(usize::from(f))
            .and_then(|t| t.cels.iter().find(|c| c.layer == cel.layer))
            .unwrap_or(cel),
        CelContent::Image { .. } => cel,
    };
    let CelContent::Image { w, h, ref pixels } = source.content else {
        return;
    };
    let layer = &ase.layers[usize::from(cel.layer)];
    let opacity = mul_un8(source.opacity, layer.opacity);
    let bytes = ase.depth.bytes();
    for row in 0..i32::from(h) {
        for col in 0..i32::from(w) {
            let (x, y) = (i32::from(source.x) + col, i32::from(source.y) + row);
            if x < 0 || y < 0 || x >= img.w as i32 || y >= img.h as i32 {
                continue;
            }
            let at = (row as usize * usize::from(w) + col as usize) * bytes;
            let Some(p) = pixels.get(at..at + bytes) else {
                return;
            };
            let src = match ase.depth {
                Depth::Rgba => [p[0], p[1], p[2], p[3]],
                Depth::Grayscale => [p[0], p[0], p[0], p[1]],
                Depth::Indexed if p[0] == ase.transparent_index && !layer.background => continue,
                Depth::Indexed => ase.palette[usize::from(p[0])],
            };
            let d = (y as usize * img.w as usize + x as usize) * 4;
            let dst = &mut img.px[d..d + 4];
            let blended = blend_normal([dst[0], dst[1], dst[2], dst[3]], src, opacity);
            dst.copy_from_slice(&blended);
        }
    }
}

/// `a * b / 255`, rounded, as Aseprite's `MUL_UN8`.
fn mul_un8(a: u8, b: u8) -> u8 {
    let t = u32::from(a) * u32::from(b) + 0x80;
    (((t >> 8) + t) >> 8) as u8
}

/// Aseprite's normal blend of `src` at `opacity` over `dst`.
fn blend_normal(dst: [u8; 4], src: [u8; 4], opacity: u8) -> [u8; 4] {
    if dst[3] == 0 {
        return [src[0], src[1], src[2], mul_un8(src[3], opacity)];
    }
    if src[3] == 0 {
        return dst;
    }
    let sa = mul_un8(src[3], opacity);
    let ra = i32::from(sa) + i32::from(dst[3]) - i32::from(mul_un8(dst[3], sa));
    let channel = |b: u8, s: u8| {
        let (b, s) = (i32::from(b), i32::from(s));
        (b + (s - b) * i32::from(sa) / ra) as u8
    };
    [
        channel(dst[0], src[0]),
        channel(dst[1], src[1]),
        channel(dst[2], src[2]),
        ra as u8,
    ]
}
