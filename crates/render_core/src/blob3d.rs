//! The shapes of a [`Blob3`] in one picture, between two ticks. [`BlobShape3d::mesh`] makes its skin.

use crate::frame3d::{fx_f, vec_f};
use crate::view3d::Box3;
use game::d3::Blob3;

mod budget;
mod skin;
pub use budget::blob_cells;
pub use skin::BlobMesh3d;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Part {
    from: [f32; 3],
    along: [f32; 3],
    radius: f32,
    material: u8,
}

/// The shapes of a blob at one moment, in metres from its middle.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BlobShape3d {
    parts: Vec<Part>,
    blend: f32,
}

/// `a + (b - a) * t`, and exactly `a` where both are the same.
fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t)
}

impl BlobShape3d {
    pub fn new(blob: &Blob3) -> BlobShape3d {
        let part = |p: &game::d3::BlobPart3| Part {
            from: vec_f(p.from),
            along: vec_f(p.to.sub_sat(p.from)),
            radius: fx_f(p.radius),
            material: p.material,
        };
        BlobShape3d {
            parts: blob.parts().iter().map(part).collect(),
            blend: fx_f(blob.blend()),
        }
    }

    /// The shapes on their way from one tick to the next. Both have as many parts, or it is the later one.
    pub fn between(before: &Blob3, now: &Blob3, t: f32) -> BlobShape3d {
        let (before, mut now) = (BlobShape3d::new(before), BlobShape3d::new(now));
        if before.parts.len() == now.parts.len() {
            let part = |a: f32, b: f32| a + (b - a) * t;
            for (a, b) in before.parts.iter().zip(&mut now.parts) {
                let (from, along) = (mix(a.from, b.from, t), mix(a.along, b.along, t));
                (b.from, b.along, b.radius) = (from, along, part(a.radius, b.radius));
            }
            now.blend = part(before.blend, now.blend);
        }
        now
    }

    /// A box that holds the skin, or `None` without parts.
    pub fn around(&self) -> Option<Box3> {
        // Two parts melt outward by at most a quarter of the blend, and any number of them by less than all of it.
        let others = self.parts.len().saturating_sub(1) as f32;
        let out = self.blend * (others * 0.25).min(1.0);
        let corners = self.parts.iter().flat_map(|p| {
            let to = [0, 1, 2].map(|k| p.from[k] + p.along[k]);
            let reach = [-1.0, 1.0].map(|side| side * (p.radius + out));
            let corner = |end: [f32; 3], by: f32| end.map(|v| v + by);
            [p.from, to]
                .into_iter()
                .flat_map(move |end| reach.map(|by| corner(end, by)))
        });
        Box3::around(corners)
    }
}
