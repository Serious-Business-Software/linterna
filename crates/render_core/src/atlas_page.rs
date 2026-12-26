//! Atlas pages as pixels.

use anyhow::{Context, ensure};
use game::Atlas;
use game::one_bit::BitPage;

/// One decoded page: its size in pixels and its RGBA bytes (straight alpha).
pub struct Page {
    pub size: [u32; 2],
    pub rgba: Vec<u8>,
}

/// Decodes every page of `atlas`; pages must be as `cargo xtask assets` writes them: 8-bit RGBA PNGs or [`BitPage`]s.
pub fn decode_pages(atlas: &Atlas) -> anyhow::Result<Vec<Page>> {
    atlas.pages.iter().map(|bytes| decode_page(bytes)).collect()
}

/// Decodes one page's bytes: a PNG, which must be 8-bit RGBA, or a [`BitPage`].
pub fn decode_page(bytes: &[u8]) -> anyhow::Result<Page> {
    if BitPage::is(bytes) {
        let page = BitPage::read(bytes).context("a one-bit atlas page is not all there")?;
        let (size, rgba) = (page.size(), page.rgba());
        return Ok(Page { size, rgba });
    }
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
