//! Atlas pages as pixels.

use anyhow::ensure;
use game::Atlas;

/// One decoded page: its size in pixels and its RGBA bytes (straight alpha).
pub struct Page {
    pub size: [u32; 2],
    pub rgba: Vec<u8>,
}

/// Decodes every page of `atlas`; pages must be 8-bit RGBA PNGs, as `cargo xtask assets` writes them.
pub fn decode_pages(atlas: &Atlas) -> anyhow::Result<Vec<Page>> {
    atlas.pages.iter().map(|bytes| decode_page(bytes)).collect()
}

/// Decodes one page's PNG bytes, which must be 8-bit RGBA.
pub fn decode_page(bytes: &[u8]) -> anyhow::Result<Page> {
    let mut reader = png::Decoder::new(bytes).read_info()?;
    let mut rgba = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut rgba)?;
    ensure!(
        info.color_type == png::ColorType::Rgba && info.bit_depth == png::BitDepth::Eight,
        "an atlas page must be 8-bit RGBA, not {:?} {:?}",
        info.color_type,
        info.bit_depth
    );
    rgba.truncate(info.buffer_size());
    Ok(Page {
        size: [info.width, info.height],
        rgba,
    })
}
