//! A game's atlas pages on the GPU: decoded from their PNG bytes into one sRGB texture array.

use crate::gpu::Gpu;
use crate::text::decode_atlas;
use anyhow::ensure;
use game::Atlas;
use game::text::FontId;

/// One decoded page: its size in pixels and its RGBA bytes (straight alpha).
pub struct Page {
    pub size: [u32; 2],
    pub rgba: Vec<u8>,
}

/// Decodes every page of `atlas`; pages must be 8-bit RGBA PNGs, as `cargo xtask assets` writes them.
pub fn decode_pages(atlas: &Atlas) -> anyhow::Result<Vec<Page>> {
    let mut out = Vec::new();
    for bytes in atlas.pages {
        let mut reader = png::Decoder::new(*bytes).read_info()?;
        let mut rgba = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut rgba)?;
        ensure!(
            info.color_type == png::ColorType::Rgba && info.bit_depth == png::BitDepth::Eight,
            "an atlas page must be 8-bit RGBA, not {:?} {:?}",
            info.color_type,
            info.bit_depth
        );
        rgba.truncate(info.buffer_size());
        out.push(Page {
            size: [info.width, info.height],
            rgba,
        });
    }
    Ok(out)
}

/// Uploads the pages of `atlas` as layers of one texture array as large as the largest page (pages sit at its top
/// left). With no atlas, or pages that do not decode, it holds one transparent texel, so sprites draw nothing. The
/// array always has at least two layers: WebGL2 would treat a one-layer array as a plain 2D texture.
pub fn upload(gpu: &Gpu, atlas: Option<&Atlas>) -> wgpu::TextureView {
    upload_with_font(gpu, atlas, None)
}

/// `upload`, with the glyph atlas of `font` (coverage as white with alpha) as the last layer, the one glyph
/// instances sample. A glyph atlas that does not decode becomes one transparent texel.
pub fn upload_with_font(
    gpu: &Gpu,
    atlas: Option<&Atlas>,
    font: Option<FontId>,
) -> wgpu::TextureView {
    let blank = || Page {
        size: [1, 1],
        rgba: vec![0; 4],
    };
    let mut pages = atlas
        .and_then(|a| decode_pages(a).ok())
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| vec![blank()]);
    if let Some(font) = font {
        pages.push(match decode_atlas(font.asset().atlas) {
            Ok((size, mut rgba)) => {
                // Straight alpha: the atlas shader premultiplies by alpha itself.
                rgba.chunks_mut(4).for_each(|t| t[..3].fill(255));
                Page { size, rgba }
            }
            Err(_) => blank(),
        });
    }
    let size = wgpu::Extent3d {
        width: pages.iter().map(|p| p.size[0]).max().unwrap_or(1),
        height: pages.iter().map(|p| p.size[1]).max().unwrap_or(1),
        depth_or_array_layers: pages.len().max(2) as u32,
    };
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("atlas"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (layer, page) in pages.iter().enumerate() {
        let [width, height] = page.size;
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: 0,
                    z: layer as u32,
                },
                aspect: wgpu::TextureAspect::All,
            },
            &page.rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * width),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
    }
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}
