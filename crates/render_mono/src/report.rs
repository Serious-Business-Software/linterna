//! What a frame could not draw, by name, so nothing goes missing in silence.

/// Something a one-bit picture leaves out or draws more plainly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// An image whose atlas page cannot be read.
    Image,
    /// Text whose font cannot be read or has no size.
    Text,
    /// A light, or something that casts a shadow in one.
    Light,
    /// An item's material; the item is drawn without it.
    Material,
    /// A render target drawn as an item.
    Target,
    /// A video frame.
    Video,
    /// Light below full from `Game::ambient`.
    Ambient,
    /// A render plan: cameras, targets, passes over the picture.
    Plan,
    /// Anything in three dimensions.
    Solid,
    /// Widgets from `Game::ui`.
    Widget,
}

impl Kind {
    pub const ALL: [Kind; 10] = [
        Kind::Image,
        Kind::Text,
        Kind::Light,
        Kind::Material,
        Kind::Target,
        Kind::Video,
        Kind::Ambient,
        Kind::Plan,
        Kind::Solid,
        Kind::Widget,
    ];

    /// What a person is told.
    pub fn message(self) -> &'static str {
        match self {
            Kind::Image => "an image could not be read and was left out",
            Kind::Text => "text at 0 px, or in a font that could not be read, was left out",
            Kind::Light => "lights and shadows are left out of a one-bit picture",
            Kind::Material => {
                "materials are left out of a one-bit picture; the item is drawn plainly"
            }
            Kind::Target => "render targets are left out of a one-bit picture",
            Kind::Video => "video is left out of a one-bit picture",
            Kind::Ambient => "a one-bit picture is always drawn in full light",
            Kind::Plan => {
                "the render plan (cameras, targets and passes) is left out of a one-bit picture"
            }
            Kind::Solid => "3D is left out of a one-bit picture",
            Kind::Widget => {
                "widgets are left out of a one-bit picture; draw the menu in `Game::draw`"
            }
        }
    }
}

/// How many of each [`Kind`] the last frame had.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Bytes of image and font pixels the renderer keeps.
    pub memory: usize,
    counts: [u32; Kind::ALL.len()],
}

impl Report {
    /// The kinds the frame had, with how many.
    pub fn found(&self) -> impl Iterator<Item = (Kind, u32)> + '_ {
        let all = Kind::ALL.into_iter().zip(self.counts);
        all.filter(|(_, count)| *count > 0)
    }

    pub fn count(&self, kind: Kind) -> u32 {
        self.counts[kind as usize]
    }

    /// Adds one, also for what a host leaves out before the renderer sees it.
    pub fn add(&mut self, kind: Kind) {
        self.counts[kind as usize] += 1;
    }
}
