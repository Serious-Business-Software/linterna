//! Drawing one scene: the order items go in, and each kind's own way.

use crate::Frame;
use crate::canvas::Canvas;
use crate::ink::{Ink, Tones};
use game::one_bit::OneBit;
use game::{BlendMode, Color, DrawList, View};

/// Everything one picture is made from.
#[derive(Clone, Copy, Debug)]
pub struct Scene<'a> {
    pub list: &'a DrawList,
    pub view: View,
    /// What is under everything; `None` is white.
    pub background: Option<Color>,
}

/// Draws scenes into one [`Frame`], keeping what it needs from one to the next.
pub struct Renderer {
    canvas: Canvas,
    tones: Tones,
}

impl Renderer {
    /// A renderer of pictures of `size` pixels.
    pub fn new(size: [u16; 2], look: OneBit) -> Renderer {
        Renderer {
            canvas: Canvas::new(size),
            tones: Tones::new(look),
        }
    }

    /// The last picture drawn, white before the first.
    pub fn frame(&self) -> &Frame {
        &self.canvas.frame
    }

    /// Draws `scene`: its background, and later its items.
    pub fn draw(&mut self, scene: &Scene) -> &Frame {
        self.canvas.clip_to(None);
        let under = scene.background.unwrap_or(Color::White).with_alpha(255);
        if let Some(ink) = Ink::new(&self.tones, under, BlendMode::Alpha, [0; 2]) {
            self.canvas.rect(self.canvas.clip, &ink);
        }
        &self.canvas.frame
    }
}
