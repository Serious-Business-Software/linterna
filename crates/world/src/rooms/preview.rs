//! A picture of a level for people and agents to look at (room generator contract, rule 30).

use super::{Level, ObjectKind, Side, TemplateSet, object_cell};
use crate::{TileCoord, TileRect};

/// Preview colours, RGB.
pub const PREVIEW_SOLID: [u8; 3] = [64, 64, 72];
pub const PREVIEW_OPEN: [u8; 3] = [208, 204, 196];
pub const PREVIEW_LEDGE: [u8; 3] = [150, 120, 80];
pub const PREVIEW_OUTSIDE: [u8; 3] = [0, 0, 0];
pub const PREVIEW_SEAL: [u8; 3] = [128, 80, 40];
pub const PREVIEW_DOOR: [u8; 3] = [40, 180, 80];
pub const PREVIEW_OUTLINE: [u8; 3] = [96, 112, 160];
pub const PREVIEW_SPAWN: [u8; 3] = [240, 140, 30];
pub const PREVIEW_LOOT: [u8; 3] = [240, 210, 40];
pub const PREVIEW_MARKER: [u8; 3] = [150, 70, 200];
pub const PREVIEW_START: [u8; 3] = [30, 90, 240];
pub const PREVIEW_EXIT: [u8; 3] = [220, 40, 40];

struct Canvas {
    bounds: TileRect,
    scale: u32,
    size: [u32; 2],
    pixels: Vec<u8>,
}

impl Canvas {
    fn pixel(&mut self, x: u32, y: u32, rgb: [u8; 3]) {
        if x < self.size[0] && y < self.size[1] {
            let i = ((y * self.size[0] + x) * 4) as usize;
            self.pixels[i..i + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
    }

    /// The top-left pixel of a cell, when it is inside the bounds.
    fn corner(&self, c: TileCoord) -> Option<[u32; 2]> {
        let x = u32::try_from(i64::from(c.x) - i64::from(self.bounds.min.x)).ok()?;
        let y = u32::try_from(i64::from(c.y) - i64::from(self.bounds.min.y)).ok()?;
        (x < self.bounds.size[0] && y < self.bounds.size[1])
            .then(|| [x * self.scale, y * self.scale])
    }

    fn cell(&mut self, c: TileCoord, rgb: [u8; 3]) {
        if let Some([px, py]) = self.corner(c) {
            for dy in 0..self.scale {
                for dx in 0..self.scale {
                    self.pixel(px + dx, py + dy, rgb);
                }
            }
        }
    }
}

fn cells(r: TileRect) -> impl Iterator<Item = TileCoord> {
    let (w, h) = (r.size[0] as i32, r.size[1] as i32);
    (0..h).flat_map(move |y| {
        (0..w).map(move |x| TileCoord {
            x: r.min.x + x,
            y: r.min.y + y,
        })
    })
}

impl Level {
    /// Draws the level as RGBA, `scale` by `scale` pixels per tile (at least 1), rows from the
    /// top: solid tiles, open cells, one-way ledges, doors in use and sealed doors (from the rooms' templates in
    /// `templates`), a 1-pixel outline per room, objects, the start and the exit. Returns the
    /// image's `[width, height]` and its pixels.
    pub fn preview_rgba(&self, templates: &TemplateSet, scale: u32) -> ([u32; 2], Vec<u8>) {
        let scale = scale.max(1);
        let size = self.bounds.size.map(|s| s * scale);
        let mut canvas = Canvas {
            bounds: self.bounds,
            scale,
            size,
            pixels: [
                PREVIEW_OUTSIDE[0],
                PREVIEW_OUTSIDE[1],
                PREVIEW_OUTSIDE[2],
                255,
            ]
            .repeat((size[0] * size[1]) as usize),
        };
        for room in &self.rooms {
            for c in cells(room.rect) {
                let tile = self.tiles.get(c);
                let rgb = match (tile.solid, tile.id) {
                    (true, _) => PREVIEW_SOLID,
                    (false, 0) => PREVIEW_OPEN,
                    (false, _) => PREVIEW_LEDGE,
                };
                canvas.cell(c, rgb);
            }
        }
        for room in &self.rooms {
            let Some(t) = templates.templates().iter().find(|t| t.id == room.template) else {
                continue;
            };
            for door in &t.doors {
                let Some([x, y]) = t.door_cells(door).next() else {
                    continue;
                };
                let size = match door.side {
                    Side::Left | Side::Right => [1, door.width],
                    Side::Top | Side::Bottom => [door.width, 1],
                };
                let min = TileCoord {
                    x: room.rect.min.x + x as i32,
                    y: room.rect.min.y + y as i32,
                };
                let rect = TileRect { min, size };
                let used = self.links.iter().any(|l| {
                    let [dx, dy] = match l.side {
                        Side::Left => [-1, 0],
                        Side::Right => [1, 0],
                        Side::Top => [0, -1],
                        Side::Bottom => [0, 1],
                    };
                    let child = TileCoord {
                        x: l.cells.min.x + dx,
                        y: l.cells.min.y + dy,
                    };
                    (l.parent == room.node && l.cells == rect)
                        || (l.child == room.node && child == rect.min && l.cells.size == rect.size)
                });
                for c in cells(rect) {
                    canvas.cell(c, if used { PREVIEW_DOOR } else { PREVIEW_SEAL });
                }
            }
        }
        for room in &self.rooms {
            let Some([x0, y0]) = canvas.corner(room.rect.min) else {
                continue;
            };
            let [w, h] = room.rect.size.map(|s| s * scale);
            for i in 0..w {
                canvas.pixel(x0 + i, y0, PREVIEW_OUTLINE);
                canvas.pixel(x0 + i, y0 + h - 1, PREVIEW_OUTLINE);
            }
            for i in 0..h {
                canvas.pixel(x0, y0 + i, PREVIEW_OUTLINE);
                canvas.pixel(x0 + w - 1, y0 + i, PREVIEW_OUTLINE);
            }
        }
        for o in &self.objects {
            let rgb = match o.kind {
                ObjectKind::Spawn => PREVIEW_SPAWN,
                ObjectKind::Loot => PREVIEW_LOOT,
                ObjectKind::Marker => PREVIEW_MARKER,
            };
            canvas.cell(object_cell(o.x, o.y, o.width, o.height), rgb);
        }
        for (c, rgb) in [(self.start, PREVIEW_START), (self.exit, PREVIEW_EXIT)] {
            if let Some(c) = c {
                canvas.cell(c, rgb);
            }
        }
        (size, canvas.pixels)
    }
}
