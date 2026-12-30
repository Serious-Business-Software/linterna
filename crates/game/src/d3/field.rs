//! Ground that a game can dig, as [`DrawItem3d::Field`](crate::d3::DrawItem3d::Field) draws it.

use super::{MeshData3d, Pose3d};
use crate::prelude::*;
use crate::{Color, Rgba};
use alloc::collections::BTreeMap;
pub use field3d::{
    Blob3, BlobFull3, BlobPart3, CellSize3, Edges3, Edited3, Field3, FieldDef3, FieldEdit3,
    FieldError3, FieldPreview3, Shape3, ShapeError3, ShapeMesh3, Surface3,
};
use fixed::{Aabb3, Fx, Vec3Fx, WorldPos3};

/// How much of ground made of shapes ([`DrawItem3d::Field`](crate::d3::DrawItem3d::Field)) shows where the game runs. A
/// game asks with [`DrawCtx::shapes_3d`](crate::progress::DrawCtx::shapes_3d), and can then draw something else, or say
/// that a mode cannot be shown. Digging, saves and replays work everywhere, with the same result.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Shapes3d {
    /// None: this target draws no 3D. The items are left out, and the game goes on.
    Missing,
    /// All of it, with plainer surfaces.
    Simpler,
    #[default]
    Full,
}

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

/// The middle and half the size of the upright box around a blob in this place, or none for a blob without parts.
pub fn blob_box_at(blob: &Blob3, pose: Pose3d) -> Option<(WorldPos3, Vec3Fx)> {
    let Aabb3 { min, max } = blob.bounds()?;
    let scale = Vec3Fx::splat(Fx::ONE);
    Some(super::splats::box_at([min, max], pose.pos, pose.rot, scale))
}

impl MeshData3d {
    /// A shape that [`Shape3::to_mesh`] made into a mesh, in the colors of `look`. Its roughness is left to the material
    /// of the draw item. Where the shape has an edge, a point is there once for each side.
    pub fn from_shape(mesh: &ShapeMesh3, look: &FieldLook3d) -> MeshData3d {
        let mut data = MeshData3d::default();
        let mut made = BTreeMap::new();
        for (triangle, normals) in mesh.triangles.iter().zip(&mesh.normals) {
            for (&point, &n) in triangle.iter().zip(normals) {
                let next = data.positions.len() as u32;
                let index = *made.entry((point, n.x, n.y, n.z)).or_insert(next);
                if index == next {
                    data.positions.push(mesh.points[point as usize]);
                    data.normals.push(n);
                    let material = mesh.materials[point as usize];
                    data.colors.push(look.color_of(material));
                }
                data.indices.push(index);
            }
        }
        data
    }
}
