//! Turns placed triangles into batches for a canvas.

use crate::{Canvas, TextureId, Triangles, Vertex};
use game::BlendMode;

/// Where one pass draws: a camera's view over an area of the scene.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Place {
    /// Units from the middle of the view to its right and top edges.
    pub half: [f32; 2],
    /// `[x, y, w, h]` in pixels of the scene.
    pub area: [u32; 4],
}

impl Place {
    /// `rel`, in units from the middle of the view and y up, as an output pixel.
    fn pixel(&self, rel: [f32; 2]) -> [f32; 2] {
        let [x, y, w, h] = self.area.map(|v| v as f32);
        let at = [
            (rel[0] / self.half[0] * 0.5 + 0.5) * w,
            (0.5 - rel[1] / self.half[1] * 0.5) * h,
        ];
        [x + at[0], y + at[1]]
    }
}

/// What a run of triangles shares.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Style {
    pub texture: Option<TextureId>,
    pub clip: [u32; 4],
    pub blend: BlendMode,
}

/// Collects triangles and hands them to the canvas whenever their style changes.
#[derive(Default)]
pub(crate) struct Pen {
    vertices: Vec<Vertex>,
    style: Style,
}

impl Pen {
    /// Forgets what an earlier picture left behind when it failed part way.
    pub fn restart(&mut self) {
        self.vertices.clear();
    }

    pub fn style(&mut self, canvas: &mut impl Canvas, style: Style) {
        if style != self.style {
            self.flush(canvas);
            self.style = style;
        }
    }

    pub fn flush(&mut self, canvas: &mut impl Canvas) {
        let Style {
            texture,
            clip,
            blend,
        } = self.style;
        if !self.vertices.is_empty() && clip[2] > 0 && clip[3] > 0 {
            canvas.triangles(&Triangles {
                vertices: &self.vertices,
                texture,
                clip,
                blend,
            });
        }
        self.vertices.clear();
    }

    /// One triangle, its corners in units from the middle of the view.
    pub fn triangle(&mut self, place: &Place, corners: [Vertex; 3]) {
        self.vertices.extend(corners.map(|c| Vertex {
            pos: place.pixel(c.pos),
            ..c
        }));
    }
}
