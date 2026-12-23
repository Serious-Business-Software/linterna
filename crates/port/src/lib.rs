//! What a system gives Linterna to draw a game. It is one of two things: a [`Renderer`], which draws whole frames
//! its own way as the engine's wgpu renderer does, or the much smaller [`Canvas`], which fills triangles and leaves
//! everything else to the engine. Nothing here knows a window, a graphics library or a system.
#![forbid(unsafe_code)]

mod canvas_renderer;
mod lights;
mod pen;
pub mod soft;
mod textures;

pub use canvas_renderer::CanvasRenderer;

use game::{BlendMode, Rgba, ScreenSetup};
use render_core::game_frame::{FrameReport, GameFrame};
use render_core::image::RgbaImage;

/// What a system can do beyond tinted, textured, see-through triangles, which every system must do. The engine
/// draws something simpler for whatever is missing.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Features {
    /// Lights that fall off smoothly, pixel by pixel.
    pub pixel_lights: bool,
    pub shadows: bool,
    pub normal_maps: bool,
    /// The game's own material shaders.
    pub materials: bool,
    /// Post passes: the engine's own and the game's.
    pub post_effects: bool,
    /// Render targets: pictures drawn during the frame and shown by its items.
    pub targets: bool,
    /// `Add`, `Multiply` and `Screen` beside plain see-through drawing.
    pub blend_modes: bool,
    /// Depth-buffered 3D scene rendering (`DrawList3d`).
    pub d3: bool,
    /// Directional shadow maps for 3D scenes.
    pub shadow_maps_3d: bool,
}

/// The screen a renderer draws to.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenInfo {
    /// Its size in pixels.
    pub size: [u32; 2],
    /// The game's screen, the edges the device covers and whether it is a phone.
    pub setup: ScreenSetup,
    /// The covered fraction at the left, top, right and bottom that the world's view keeps clear of.
    pub safe: [f32; 4],
}

impl ScreenInfo {
    /// A screen of `size` pixels with nothing covered, showing the landscape virtual screen.
    pub fn new(size: [u32; 2]) -> ScreenInfo {
        ScreenInfo {
            size,
            setup: ScreenSetup::default(),
            safe: [0.0; 4],
        }
    }
}

/// Why a system could not draw, in words for a log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenderError(pub String);

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for RenderError {}

/// Draws whole frames.
pub trait Renderer {
    fn features(&self) -> Features;
    /// The screen opened or changed. Always called before the first frame.
    fn resize(&mut self, screen: ScreenInfo);
    /// Draws and shows `frame`. `Ok(None)` when the screen could not be drawn to just now.
    fn draw(&mut self, frame: &GameFrame) -> Result<Option<FrameReport>, RenderError>;
    /// The last picture shown, for tests and screenshots, where the system can give it.
    fn read(&mut self) -> Option<RgbaImage> {
        None
    }
}

/// A texture's name, chosen by whoever fills it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TextureId(pub u32);

/// One triangle corner.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vertex {
    /// In pixels of the picture, right and down from its top left corner. It may lie outside.
    pub pos: [f32; 2],
    /// In texels of the texture, right and down from its top left corner.
    pub uv: [f32; 2],
    /// Red, green and blue in linear light, 0 to 1, then alpha: not multiplied into the colour. It multiplies the
    /// texture and blends evenly from corner to corner.
    pub color: [f32; 4],
}

/// Triangles drawn the same way, in order: three vertices each, wound either way.
#[derive(Clone, Copy, Debug)]
pub struct Triangles<'a> {
    pub vertices: &'a [Vertex],
    /// Sampled at the nearest texel. `None` draws the corner colours alone.
    pub texture: Option<TextureId>,
    /// The pixels that may change, `[x, y, w, h]`. It may reach past the picture.
    pub clip: [u32; 4],
    /// Always `Alpha` on a canvas without `blend_modes`.
    pub blend: BlendMode,
}

/// Fills triangles: all a simple system has to do. A pixel belongs to the triangle that covers its centre, and two
/// triangles that share an edge never both draw a pixel on it.
pub trait Canvas {
    /// Whether `Add`, `Multiply` and `Screen` draw. `Alpha` always does.
    fn blend_modes(&self) -> bool {
        false
    }
    /// The picture is `size` pixels from the next `begin` on.
    fn resize(&mut self, size: [u32; 2]);
    /// Fills or replaces texture `id`: sRGB, with alpha not multiplied into the colour. An atlas page is at most
    /// 2048 pixels a side; a system with smaller textures splits them itself.
    fn texture(&mut self, id: TextureId, image: &RgbaImage) -> Result<(), RenderError>;
    /// Starts a picture, all of it `clear`.
    fn begin(&mut self, clear: Rgba);
    /// Draws over what is there, in linear light where the system can. A texture that was never filled draws
    /// nothing.
    fn triangles(&mut self, batch: &Triangles);
    /// Shows the picture: false when the screen could not be drawn to just now.
    fn present(&mut self) -> Result<bool, RenderError>;
    /// The last picture shown, where the system can give it.
    fn read(&mut self) -> Option<RgbaImage> {
        None
    }
}
