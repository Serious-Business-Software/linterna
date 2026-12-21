//! The textures a canvas has been given.

use crate::{Canvas, RenderError, TextureId};
use render_core::image::RgbaImage;
use render_core::sprites::{ALL_KINDS, SPRITE_FRAMES, SPRITE_SIZE, generate_all_layers};

#[derive(Default)]
pub(crate) struct Textures {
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
}
