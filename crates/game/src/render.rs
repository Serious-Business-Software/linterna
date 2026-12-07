//! What a game asks of the renderer beyond its draw list: cameras with viewports, render targets, post passes,
//! material parameters and a fixed low resolution. Plain data with no GPU types; `Game::render` writes a
//! `RenderPlan` for each tick and the renderer reads it. Nothing here feeds back into the simulation.

use crate::draw::{Rgba, SpriteId};
use fixed::Fx;
use std::ops::RangeInclusive;

/// One of up to four cameras. Cameras draw in ascending id, later over earlier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CameraId(pub u8);

/// A render target. Targets render in ascending id, and inside a target only lower ids can be drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TargetId(pub u16);

/// A material shader, named as in its [`ShaderSource`]. Two ids are equal when their names are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MaterialId(&'static str);

impl MaterialId {
    pub const fn new(name: &'static str) -> MaterialId {
        MaterialId(name)
    }

    pub const fn name(self) -> &'static str {
        self.0
    }
}

/// Which function a shader file provides: `material` for sprite-like items or `post` for a full-screen pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShaderKind {
    Material,
    Post,
}

/// A game's WGSL, usually embedded with `include_str!`. `name` is the file stem, `shaders/<name>.wgsl`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShaderSource {
    pub name: &'static str,
    pub kind: ShaderKind,
    pub wgsl: &'static str,
}

impl ShaderSource {
    pub const fn material(name: &'static str, wgsl: &'static str) -> ShaderSource {
        ShaderSource {
            name,
            kind: ShaderKind::Material,
            wgsl,
        }
    }

    pub const fn post(name: &'static str, wgsl: &'static str) -> ShaderSource {
        ShaderSource {
            name,
            kind: ShaderKind::Post,
            wgsl,
        }
    }
}

const HALF: Fx = Fx(1 << 15);

/// Fractions of the scene, origin top left, y down. Each field is an `Fx` in 0..=1 (raw 0..=65536).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Viewport {
    pub x: Fx,
    pub y: Fx,
    pub w: Fx,
    pub h: Fx,
}

impl Viewport {
    pub const FULL: Viewport = Viewport::new(Fx::ZERO, Fx::ZERO, Fx::ONE, Fx::ONE);
    pub const LEFT_HALF: Viewport = Viewport::new(Fx::ZERO, Fx::ZERO, HALF, Fx::ONE);
    pub const RIGHT_HALF: Viewport = Viewport::new(HALF, Fx::ZERO, HALF, Fx::ONE);
    pub const TOP_HALF: Viewport = Viewport::new(Fx::ZERO, Fx::ZERO, Fx::ONE, HALF);
    pub const BOTTOM_HALF: Viewport = Viewport::new(Fx::ZERO, HALF, Fx::ONE, HALF);

    pub const fn new(x: Fx, y: Fx, w: Fx, h: Fx) -> Viewport {
        Viewport { x, y, w, h }
    }

    /// 0 top left, 1 top right, 2 bottom left, 3 bottom right (counted modulo 4).
    pub const fn quadrant(index: u8) -> Viewport {
        let x = if index % 2 == 1 { HALF } else { Fx::ZERO };
        let y = if index % 4 >= 2 { HALF } else { Fx::ZERO };
        Viewport::new(x, y, HALF, HALF)
    }

    /// `[x, y, w, h]` in whole pixels of an area of `size`, or `None` when that is empty. Each edge is
    /// `floor(clamp(f, 0, 1) * n)`, so neighbouring viewports share edges with no gap or overlap.
    pub fn pixels(self, size: [u32; 2]) -> Option<[u32; 4]> {
        let edge = |f: i64, n: u32| (f.clamp(0, 65536) as u64 * u64::from(n) / 65536) as u32;
        let span = |start: Fx, len: Fx, n: u32| {
            let a = edge(i64::from(start.0), n);
            let b = edge((i64::from(start.0) + i64::from(len.0)).min(65536), n);
            (a, b.saturating_sub(a))
        };
        let (x, w) = span(self.x, self.w, size[0]);
        let (y, h) = span(self.y, self.h, size[1]);
        (w > 0 && h > 0).then_some([x, y, w, h])
    }
}

/// An inclusive range of sprite layers. Shapes are layer 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayerRange {
    pub min: i8,
    pub max: i8,
}

impl LayerRange {
    pub const ALL: LayerRange = LayerRange {
        min: i8::MIN,
        max: i8::MAX,
    };

    pub const fn contains(self, layer: i8) -> bool {
        self.min <= layer && layer <= self.max
    }
}

impl From<RangeInclusive<i8>> for LayerRange {
    fn from(r: RangeInclusive<i8>) -> LayerRange {
        LayerRange {
            min: *r.start(),
            max: *r.end(),
        }
    }
}

/// `World` runs over the scene after lighting and before screen items; `Final` runs over everything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PostStage {
    World,
    Final,
}

/// An extra texture for a material or a pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureRef {
    Target(TargetId),
    Sprite { sprite: SpriteId, frame: u16 },
}

/// A full-screen pass. Sizes are in virtual pixels (1/720 of the output height).
#[derive(Clone, Debug, PartialEq)]
pub enum PostPass {
    Bloom {
        threshold: u8,
        intensity: Fx,
        radius: u8,
    },
    Crt {
        curvature: Fx,
        scanlines: u8,
        mask: u8,
    },
    Grade {
        exposure: Fx,
        contrast: Fx,
        saturation: Fx,
        tint: Rgba,
    },
    Lut {
        lut: SpriteId,
        frame: u16,
        strength: u8,
    },
    Vignette {
        strength: u8,
        radius: Fx,
        color: Rgba,
    },
    Pixelate {
        cell: u8,
    },
    Chromatic {
        offset: Fx,
    },
    Custom {
        shader: &'static str,
        params: [[Fx; 4]; 4],
        textures: [Option<TextureRef>; 2],
    },
}

/// The quality tier. `Reduced` changes only bloom and the target size cap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    Full,
    Reduced,
}

/// A material on one drawn item, with four numbers of its own (`custom` in the shader).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MaterialUse {
    pub material: MaterialId,
    pub params: [Fx; 4],
}

impl MaterialUse {
    pub const fn new(material: MaterialId, params: [Fx; 4]) -> MaterialUse {
        MaterialUse { material, params }
    }
}
