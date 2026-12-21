//! Draws whole frames on anything that fills triangles.

use crate::lights::Lights;
use crate::pen::{Pen, Place, Quad, Style, Zoom};
use crate::textures::Textures;
use crate::{Canvas, Features, RenderError, Renderer, ScreenInfo, TextureId, Vertex};
use game::render::{PostPass, Quality, TransitionShape};
use game::{BlendMode, Color, Rgba};
use render_core::frame::{
    AtlasInstance, FILL_BIT, Frame, GLYPH_PAGE_BIT, Pipe, SHADOW_LIGHT_BIT, SNAP_BIT,
    build_frame_items_on, screen_camera, screen_camera_in, undrawn_text_message,
};
use render_core::game_frame::{FrameReport, GameFrame};
use render_core::image::RgbaImage;
use render_core::instance::SpriteInstance;
use render_core::palette::{clear_color, linear_to_srgb, palette_linear, srgb_to_linear};
use render_core::plan::uniforms::fx_to_f32;
use render_core::plan::{
    BackendKind, DeviceCaps, MAX_TARGET_SIDE, Owner, Pass, PlanWarning, items, lights_in,
    occluders, pass_text, resolve_for,
};
use render_core::present::Camera;
use render_core::scissor::clip_scissor_in;
use render_core::sprites::SPRITE_SIZE;
use std::f32::consts::TAU;
use std::ops::Range;

const CAPS: DeviceCaps = DeviceCaps {
    max_texture_side: MAX_TARGET_SIDE,
    float_render: false,
    backend: BackendKind::Other,
};

/// A [`Renderer`] for any [`Canvas`]: the engine places, orders and cuts every item, and the canvas fills triangles.
/// It draws cameras, layers, sprites, text, fills, shapes and meshes; what it cannot draw is in the frame's report.
pub struct CanvasRenderer<C> {
    canvas: C,
    screen: ScreenInfo,
    textures: Textures,
    pen: Pen,
    frame: Frame,
    palette: [[f32; 4]; 16],
}

/// The placed screen, its size and its bleed, as `clip_scissor_in` takes them.
type ScreenClips = ([u32; 4], [u16; 2], Option<[u32; 4]>);

/// One pass's items and where they go.
struct Job<'a> {
    items: Vec<usize>,
    cameras: [&'a Camera; 2],
    place: Place,
    /// The scene pixels that may change.
    bounds: [u32; 4],
    /// The ambient light: 255, full daylight, on the screen.
    ambient: u8,
    /// A colour for the whole area first, linear.
    clear: Option<[f32; 4]>,
    /// Whether an earlier camera drew here, so light must fall on its picture and not on the background alone.
    over: bool,
    /// What item clips map through; none in the world.
    clips: Option<ScreenClips>,
}

impl<C: Canvas> CanvasRenderer<C> {
    /// A renderer on `canvas`, which `resize` opens.
    pub fn new(canvas: C) -> CanvasRenderer<C> {
        CanvasRenderer {
            canvas,
            screen: ScreenInfo::new([0, 0]),
            textures: Textures::default(),
            pen: Pen::default(),
            frame: Frame::default(),
            palette: palette_linear(),
        }
    }

    pub fn canvas(&mut self) -> &mut C {
        &mut self.canvas
    }

    fn passes(&mut self, game: &GameFrame, report: &mut FrameReport) -> Result<(), RenderError> {
        let (size, setup) = (self.screen.size, self.screen.setup);
        let (resolved, warnings) = resolve_for(game.plan, size, &CAPS, Quality::Reduced, &setup);
        report.warnings = warnings;
        let (mut scene, mut zoom) = (resolved.scene(), Zoom::NONE);
        let mut drawn: Vec<[u32; 4]> = Vec::new();
        for pass in resolved.passes() {
            if let Pass::Upscale { from, rect, .. } = pass {
                zoom.offset = [rect[0], rect[1]].map(|v| v as f32);
                zoom.scale = [0, 1].map(|i| rect[i + 2] as f32 / from[i] as f32);
            }
        }
        for pass in resolved.passes() {
            match pass {
                Pass::Camera {
                    rect,
                    clear,
                    ambient,
                    ..
                } => {
                    let Some(camera) = pass.projection_in(&game.view, self.screen.safe) else {
                        continue;
                    };
                    let place = Place {
                        half: camera.half_extent_units,
                        area: *rect,
                        zoom,
                    };
                    let mut items = items(&resolved, pass, game.curr, &mut report.warnings);
                    items.extend(lights_in(pass, game.curr, &game.view, self.screen.safe));
                    let job = Job {
                        items,
                        cameras: [&camera, &screen_camera()],
                        place,
                        bounds: *rect,
                        ambient: ambient.unwrap_or(game.ambient),
                        // See-through colours lie over black.
                        clear: clear.map(|c| {
                            let [r, g, b, a] = linear(c.packed());
                            [r * a, g * a, b * a, 1.0]
                        }),
                        over: drawn.iter().any(|d| overlap(d, rect)),
                        clips: None,
                    };
                    drawn.push(*rect);
                    self.draw_items(game, &job, report)?;
                }
                Pass::Screen { rect } if rect[2] > 0 && rect[3] > 0 => {
                    let setup = setup.scaled(size, scene);
                    let (camera, area) = screen_camera_in(&setup, scene);
                    let bleed = setup.screen.bleed.then_some([0, 0, scene[0], scene[1]]);
                    let job = Job {
                        items: items(&resolved, pass, game.curr, &mut report.warnings),
                        cameras: [&camera; 2],
                        place: Place {
                            half: camera.half_extent_units,
                            area,
                            zoom,
                        },
                        bounds: bleed.unwrap_or(*rect),
                        ambient: 255,
                        clear: None,
                        over: false,
                        clips: Some((*rect, setup.screen.size, bleed)),
                    };
                    self.draw_items(game, &job, report)?;
                }
                Pass::Upscale { .. } => (scene, zoom) = (size, Zoom::NONE),
                Pass::Post {
                    owner, pass, area, ..
                } if !matches!(owner, Owner::Target(_)) => {
                    let place = Place {
                        half: [1.0; 2],
                        area: *area,
                        zoom,
                    };
                    self.post(&place, pass, report);
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// A scene transition covers as a fade, whatever its shape, so the change behind it stays hidden. No other post
    /// pass draws.
    fn post(&mut self, place: &Place, pass: &PostPass, report: &mut FrameReport) {
        let PostPass::Transition {
            shape,
            coverage,
            color,
            ..
        } = pass
        else {
            let text = format!("post pass not drawn on this screen: {}", pass_text(pass));
            return note(report, text);
        };
        if *shape != TransitionShape::Fade {
            note(
                report,
                format!("transition drawn as a fade on this screen: {shape:?}"),
            );
        }
        let mut color = linear(color.packed());
        color[3] *= fx_to_f32(*coverage).clamp(0.0, 1.0);
        self.pen.lights = None;
        self.cover(place, color);
    }

    /// Draws `color` over the whole area of `place`.
    fn cover(&mut self, place: &Place, color: [f32; 4]) {
        self.wash(place, color, BlendMode::Alpha);
    }

    /// Lets the light fall on what earlier cameras drew in the area of `place`: multiplied by it, or darkened by its
    /// mean level on a canvas that cannot multiply.
    fn shade(&mut self, place: &Place, lamps: bool, report: &mut FrameReport) {
        if self.canvas.blend_modes() {
            return self.wash(place, [1.0; 4], BlendMode::Multiply);
        }
        if lamps {
            let text = "lights drawn without colour on lower cameras on this screen";
            note(report, text.into());
        }
        self.pen.dims = true;
        self.cover(place, [0.0; 4]);
        self.pen.dims = false;
    }

    fn wash(&mut self, place: &Place, color: [f32; 4], blend: BlendMode) {
        self.style(None, place.zoom.rect(place.area), blend);
        let quad = Quad {
            center: [0.0; 2],
            half: place.half,
            angle: 0.0,
            uv: [0.0; 4],
            color,
            snap: false,
        };
        self.pen.quad(place, &quad);
    }

    fn style(&mut self, texture: Option<TextureId>, clip: [u32; 4], blend: BlendMode) {
        let style = Style {
            texture,
            clip,
            blend,
        };
        self.pen.style(&mut self.canvas, style);
    }

    fn draw_items(
        &mut self,
        game: &GameFrame,
        job: &Job,
        report: &mut FrameReport,
    ) -> Result<(), RenderError> {
        let mut frame = std::mem::take(&mut self.frame);
        let lists = [game.prev, game.curr];
        build_frame_items_on(lists, &job.items, game.alpha, job.cameras, &mut frame);
        for &(font, px) in &frame.undrawn_text {
            note(report, undrawn_text_message(font, px));
        }
        frame.ambient = job.ambient;
        frame.ambient_scale = game.plan.ambient_scale_mode();
        self.pen.lights = Lights::of(&frame, &self.palette, linear);
        let lit = self.pen.lights.is_some();
        // The light falls on what is behind the items too.
        if let Some(color) = job.clear {
            self.cover(&job.place, color);
        } else if lit && job.over {
            self.shade(&job.place, !frame.lights.is_empty(), report);
        } else if lit {
            self.cover(&job.place, clear_linear(game.background));
        }
        lights_note(&frame, game, report);
        for (n, batch) in frame.batches.iter().enumerate() {
            let clip = match (frame.clip(n), job.clips) {
                (Some(clip), Some((rect, size, bleed))) => clip_scissor_in(clip, rect, size, bleed),
                _ => job.bounds,
            };
            let clip = job.place.zoom.rect(clip);
            let mut blend = frame.blend(n);
            if blend != BlendMode::Alpha && !self.canvas.blend_modes() {
                note(
                    report,
                    format!("blend mode drawn as see-through on this screen: {blend:?}"),
                );
                blend = BlendMode::Alpha;
            }
            let pipe = match batch.pipe {
                Pipe::Material {
                    family,
                    source,
                    material,
                } => {
                    let name = material.name();
                    note(
                        report,
                        format!("material drawn plainly on this screen: {name}"),
                    );
                    family.plain(source)
                }
                pipe => pipe,
            };
            let range = batch.range.start as usize..batch.range.end as usize;
            let look = (clip, blend);
            // What multiplies the lit world is not lit again.
            let lights = match blend {
                BlendMode::Multiply => self.pen.lights.take(),
                _ => None,
            };
            match pipe {
                // What shows a render target is left out: a canvas draws only the screen.
                Pipe::Target(id) => report.warnings.push(PlanWarning::TargetMissing(id)),
                Pipe::Mesh | Pipe::TexturedMesh => {
                    self.mesh(&frame, pipe, range, &job.place, look)?
                }
                _ => {
                    for i in range {
                        self.item(&frame, pipe, i, &job.place, look)?;
                    }
                }
            }
            self.pen.lights = self.pen.lights.take().or(lights);
        }
        self.frame = frame;
        Ok(())
    }

    /// Draws instance `i` of `pipe`.
    fn item(
        &mut self,
        frame: &Frame,
        pipe: Pipe,
        i: usize,
        place: &Place,
        (clip, blend): ([u32; 4], BlendMode),
    ) -> Result<(), RenderError> {
        match pipe {
            Pipe::Shapes | Pipe::TransformedShapes => {
                let sheet = self.textures.shapes(&mut self.canvas)?;
                self.style(Some(sheet), clip, blend);
                let turned = pipe == Pipe::TransformedShapes;
                let quad = shape(&frame.shapes[i], turned, &self.palette);
                self.pen.quad(place, &quad);
            }
            Pipe::Atlas | Pipe::TransformedAtlas => {
                let s = &frame.sprites[i];
                if pipe == Pipe::Atlas && s.packed & FILL_BIT != 0 {
                    self.style(None, clip, blend);
                    let color = linear(s.rect[0]);
                    match s.rect[1] {
                        0 => self.pen.quad(place, &fill(s, color)),
                        _ => self.pen.ellipse(place, s.pos, s.half, color),
                    }
                    return Ok(());
                }
                let slot = (s.packed & 0xff) as usize;
                let glyph = pipe == Pipe::Atlas && s.packed & GLYPH_PAGE_BIT != 0;
                let texture = match (glyph, frame.font, frame.atlas) {
                    (true, Some(font), _) => self.textures.glyphs(&mut self.canvas, font, slot)?,
                    (false, _, Some(atlas)) => {
                        self.textures.page(&mut self.canvas, atlas, slot, false)?
                    }
                    _ => None,
                };
                if texture.is_none() {
                    return Ok(());
                }
                self.style(texture, clip, blend);
                let word = frame.sprite_colors.get(i).copied().unwrap_or(0);
                let color = match word {
                    0 => self.palette[(s.packed >> 8 & 15) as usize],
                    word => linear(word),
                };
                let quad = sprite(s, pipe == Pipe::TransformedAtlas, color);
                self.pen.quad(place, &quad);
                // A flash is the sprite's silhouette over it, as see-through as the flash is weak.
                let flash = frame.sprite_flashes.get(i).copied().unwrap_or(0);
                if let (true, Some(atlas)) = (flash != 0, frame.atlas) {
                    let [r, g, b, a] = linear(flash);
                    let white = self.textures.page(&mut self.canvas, atlas, slot, true)?;
                    self.style(white, clip, blend);
                    let color = [r, g, b, a * color[3]];
                    self.pen.quad(place, &Quad { color, ..quad });
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Draws the triangles `range` of the frame's meshes, all cut alike for their light, since they share sides.
    fn mesh(
        &mut self,
        frame: &Frame,
        pipe: Pipe,
        range: Range<usize>,
        place: &Place,
        (clip, blend): ([u32; 4], BlendMode),
    ) -> Result<(), RenderError> {
        let corner = |i: usize| match pipe {
            Pipe::Mesh => {
                let v = &frame.meshes[i];
                (v.pos, [0.0; 2], v.color, None)
            }
            _ => {
                let v = &frame.textured[i];
                (v.pos, v.uv, v.color, Some(v.page as usize))
            }
        };
        let (mut low, mut high, mut side) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2], 0f32);
        for first in range.clone().step_by(3) {
            let at = [first, first + 1, first + 2].map(|i| corner(i).0);
            for n in 0..2 {
                let [a, b, c] = at.map(|p| p[n]);
                let (least, most) = (a.min(b).min(c), a.max(b).max(c));
                (low[n], high[n]) = (low[n].min(least), high[n].max(most));
                side = side.max(most - least);
            }
        }
        let parts = self.pen.parts(low, high, side);
        for first in range.step_by(3) {
            let texture = match (corner(first).3, frame.atlas) {
                (Some(page), Some(atlas)) => {
                    let id = self.textures.page(&mut self.canvas, atlas, page, false)?;
                    if id.is_none() {
                        continue;
                    }
                    id
                }
                _ => None,
            };
            self.style(texture, clip, blend);
            let corners = [first, first + 1, first + 2].map(|i| {
                let (pos, uv, color, _) = corner(i);
                let color = linear(color);
                Vertex { pos, uv, color }
            });
            self.pen.triangle(place, corners, parts, false);
        }
        Ok(())
    }
}

/// `Rgba::packed` as linear light with its alpha.
fn linear(word: u32) -> [f32; 4] {
    let [r, g, b, a] = word.to_le_bytes();
    let [r, g, b] = [r, g, b].map(srgb_to_linear);
    [r, g, b, f32::from(a) / 255.0]
}

/// The top 16 bits of a packed word as an angle in radians.
fn angle(packed: u32) -> f32 {
    (packed >> 16) as f32 * TAU / 65536.0
}

fn flipped([left, top, right, bottom]: [f32; 4], x: bool, y: bool) -> [f32; 4] {
    let (left, right) = if x { (right, left) } else { (left, right) };
    let (top, bottom) = if y { (bottom, top) } else { (top, bottom) };
    [left, top, right, bottom]
}

fn shape(s: &SpriteInstance, turned: bool, palette: &[[f32; 4]; 16]) -> Quad {
    let side = SPRITE_SIZE as f32;
    let left = f32::from(s.sprite()) * side;
    let uv = [left, 0.0, left + side, side];
    let half = [s.extra & 0xffff, s.extra >> 16].map(|v| v as f32 / 16.0);
    let (tint, uv, angle) = match turned {
        true => (
            s.packed >> 8,
            flipped(uv, s.transformed_flip_x(), s.transformed_flip_y()),
            angle(s.packed),
        ),
        false => (u32::from(s.tint()), uv, 0.0),
    };
    Quad {
        center: s.pos,
        half,
        angle,
        uv,
        color: palette[(tint & 15) as usize],
        snap: false,
    }
}

fn fill(s: &AtlasInstance, color: [f32; 4]) -> Quad {
    Quad {
        center: s.pos,
        half: s.half,
        angle: 0.0,
        uv: [0.0; 4],
        color,
        snap: s.packed & SNAP_BIT != 0,
    }
}

fn sprite(s: &AtlasInstance, turned: bool, color: [f32; 4]) -> Quad {
    let pair = |v: u32| [(v & 0xffff) as f32, (v >> 16) as f32];
    let ([x, y], [w, h]) = (pair(s.rect[0]), pair(s.rect[1]));
    let uv = [x, y, x + w, y + h];
    match turned {
        true => Quad {
            angle: angle(s.packed),
            uv: flipped(uv, s.transformed_flip_x(), s.transformed_flip_y()),
            snap: false,
            ..fill(s, color)
        },
        false => Quad {
            uv: flipped(uv, s.packed >> 16 & 1 == 1, false),
            ..fill(s, color)
        },
    }
}

/// Whether two areas `[x, y, w, h]` share a pixel.
fn overlap(a: &[u32; 4], b: &[u32; 4]) -> bool {
    (0..2).all(|i| a[i] < b[i] + b[i + 2] && b[i] < a[i] + a[i + 2])
}

/// The colour behind the world, linear and opaque.
fn clear_linear(background: Option<Color>) -> [f32; 4] {
    clear_color(background).map(|v| v as f32)
}

/// Says once in the report what is drawn more simply here.
fn note(report: &mut FrameReport, text: String) {
    if !report.fallbacks.contains(&text) {
        report.fallbacks.push(text);
    }
}

/// Says what the lights of `frame` go without.
fn lights_note(frame: &Frame, game: &GameFrame, report: &mut FrameReport) {
    if frame.ambient == 255 || frame.lights.is_empty() {
        return;
    }
    note(
        report,
        "lights blended between corners on this screen".into(),
    );
    let casts = frame
        .lights
        .iter()
        .any(|l| l.packed & SHADOW_LIGHT_BIT != 0);
    if casts && !occluders(game.curr).is_empty() {
        note(report, "lights cast no shadows on this screen".into());
    }
    if !frame.sprite_normals.is_empty() {
        note(report, "normal maps drawn flat on this screen".into());
    }
}

impl<C: Canvas> Renderer for CanvasRenderer<C> {
    fn features(&self) -> Features {
        Features {
            blend_modes: self.canvas.blend_modes(),
            ..Features::default()
        }
    }

    fn resize(&mut self, screen: ScreenInfo) {
        self.screen = screen;
        self.canvas.resize(screen.size);
    }

    fn draw(&mut self, game: &GameFrame) -> Result<Option<FrameReport>, RenderError> {
        if self.screen.size.contains(&0) {
            return Ok(None);
        }
        let [r, g, b, _] = clear_linear(game.background).map(linear_to_srgb);
        self.canvas.begin(Rgba::rgb(r, g, b));
        self.pen.restart();
        let mut report = FrameReport::default();
        self.passes(game, &mut report)?;
        self.pen.flush(&mut self.canvas);
        // Each warning once, in the order found.
        let mut warnings = Vec::new();
        for w in report.warnings.drain(..) {
            if !warnings.contains(&w) {
                warnings.push(w);
            }
        }
        report.warnings = warnings;
        Ok(self.canvas.present()?.then_some(report))
    }

    fn read(&mut self) -> Option<RgbaImage> {
        self.canvas.read()
    }
}
