//! Ground that a game can dig, as [`DrawItem3d::Field`](crate::d3::DrawItem3d::Field) draws it.

use crate::prelude::*;
use crate::{Color, Rgba};
pub use field3d::{
    CellSize3, Edited3, Field3, FieldDef3, FieldEdit3, FieldError3, Shape3, Surface3,
};

/// How the materials of a [`Field3`] look. The field itself only has their numbers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldLook3d {
    /// The color of each material, by its number. Where two meet they blend across one cell. A number past the end takes
    /// the last one, and without any all are white. The ground is solid, so transparency is left out.
    pub colors: Vec<Color>,
    /// Of the whole field, from 0 for a mirror to 255 for chalk.
    pub roughness: u8,
}

impl FieldLook3d {
    /// One color for each material, on dull ground.
    pub fn colors(colors: &[Color]) -> FieldLook3d {
        FieldLook3d {
            colors: colors.to_vec(),
            roughness: 230,
        }
    }

    /// The color that a material is drawn in.
    pub fn color_of(&self, material: u8) -> Rgba {
        let color = self.colors.get(usize::from(material));
        let color = color.or(self.colors.last()).unwrap_or(&Color::White);
        Rgba {
            a: 255,
            ..color.rgba()
        }
    }
}
