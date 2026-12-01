//! What a game asks the renderer to draw, and where to look.

use fixed::{Fx, Vec2Fx, WorldPos};

/// A named palette entry. The renderer owns the actual RGB values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    Clear = 0,
    White,
    Gray,
    Red,
    Orange,
    Yellow,
    Green,
    Cyan,
    Blue,
    Purple,
    Pink,
    Black,
    /// A dark slate between the background and `Gray`, for things remembered but not seen now.
    Dim,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DrawItem {
    Rect {
        center: WorldPos,
        half: Vec2Fx,
        color: Color,
    },
    Circle {
        center: WorldPos,
        radius: Fx,
        color: Color,
    },
    /// `pos` is the centre of the digit run.
    Number {
        pos: WorldPos,
        value: u32,
        digit_height: Fx,
        color: Color,
    },
}

/// The camera a game wants: the point to centre on and the visible half height.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    pub center: WorldPos,
    pub half_height: Fx,
}

/// Items with a stable id (so the renderer can pair them across ticks to interpolate) and a `snap`
/// flag meaning "do not interpolate from the previous position" (a teleport).
#[derive(Default)]
pub struct DrawList {
    items: Vec<(u32, bool, DrawItem)>,
}

impl DrawList {
    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn push(&mut self, id: u32, snap: bool, item: DrawItem) {
        self.items.push((id, snap, item));
    }

    pub fn items(&self) -> &[(u32, bool, DrawItem)] {
        &self.items
    }
}
