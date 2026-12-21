//! The textures a canvas has been given: the generated shapes, then each atlas page and font page as it is first
//! drawn.

use crate::{Canvas, RenderError, TextureId};
use game::Atlas;
use game::text::FontId;
use render_core::atlas_page::decode_page;
use render_core::image::RgbaImage;
use render_core::sprites::{ALL_KINDS, SPRITE_FRAMES, SPRITE_SIZE, generate_all_layers};
use render_core::text::decode_atlas;
use std::collections::HashMap;

/// A page, by the address of its packed bytes, which are part of the program or leaked, so never reused, and whether
/// it is its silhouette.
type Key = (usize, bool);

#[derive(Default)]
pub(crate) struct Textures {
    /// `None` for a page that does not decode, so it draws nothing and is not tried again.
    pages: HashMap<Key, Option<TextureId>>,
    shapes: Option<TextureId>,
    next: u32,
}

impl Textures {
    fn give(
        &mut self,
        canvas: &mut impl Canvas,
        image: &RgbaImage,
    ) -> Result<TextureId, RenderError> {
        let id = TextureId(self.next);
        canvas.texture(id, image)?;
        self.next += 1;
        Ok(id)
    }

    /// The generated shapes side by side: kind `k` starts `k * SPRITE_SIZE` texels in.
    pub fn shapes(&mut self, canvas: &mut impl Canvas) -> Result<TextureId, RenderError> {
        if let Some(id) = self.shapes {
            return Ok(id);
        }
        let layers = generate_all_layers();
        let row = SPRITE_SIZE as usize * 4;
        let first = layers.iter().step_by(SPRITE_FRAMES as usize);
        let kinds: Vec<_> = first.take(ALL_KINDS as usize).collect();
        let pixels = (0..SPRITE_SIZE as usize)
            .flat_map(|y| kinds.iter().flat_map(move |k| &k[y * row..][..row]))
            .copied()
            .collect();
        let sheet = RgbaImage {
            width: SPRITE_SIZE * ALL_KINDS,
            height: SPRITE_SIZE,
            pixels,
        };
        let id = self.give(canvas, &sheet)?;
        self.shapes = Some(id);
        Ok(id)
    }

    /// Page `page` of `atlas`: all of it white, its alpha kept, for a `silhouette`.
    pub fn page(
        &mut self,
        canvas: &mut impl Canvas,
        atlas: &'static Atlas,
        page: usize,
        silhouette: bool,
    ) -> Result<Option<TextureId>, RenderError> {
        let Some(bytes) = atlas.pages.get(page) else {
            return Ok(None);
        };
        self.decoded(canvas, (bytes.as_ptr() as usize, silhouette), || {
            let page = decode_page(bytes).ok()?;
            let ([width, height], mut pixels) = (page.size, page.rgba);
            if silhouette {
                whiten(&mut pixels);
            }
            Some(RgbaImage {
                width,
                height,
                pixels,
            })
        })
    }

    /// The glyphs of font `slot` of a chain: white, with each glyph's coverage as alpha.
    pub fn glyphs(
        &mut self,
        canvas: &mut impl Canvas,
        font: FontId,
        slot: usize,
    ) -> Result<Option<TextureId>, RenderError> {
        let Some(asset) = font.assets().nth(slot) else {
            return Ok(None);
        };
        self.decoded(canvas, (asset.atlas.as_ptr() as usize, false), || {
            let ([width, height], mut pixels) = decode_atlas(asset.atlas).ok()?;
            whiten(&mut pixels);
            Some(RgbaImage {
                width,
                height,
                pixels,
            })
        })
    }

    fn decoded(
        &mut self,
        canvas: &mut impl Canvas,
        key: Key,
        decode: impl FnOnce() -> Option<RgbaImage>,
    ) -> Result<Option<TextureId>, RenderError> {
        if let Some(id) = self.pages.get(&key) {
            return Ok(*id);
        }
        let id = match decode() {
            Some(image) => Some(self.give(canvas, &image)?),
            None => None,
        };
        self.pages.insert(key, id);
        Ok(id)
    }
}

/// Every texel white, with its alpha as it is.
fn whiten(pixels: &mut [u8]) {
    pixels.chunks_mut(4).for_each(|t| t[..3].fill(255));
}
