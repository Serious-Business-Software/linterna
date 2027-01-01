//! What goes into the maps of lamps, placed so that a map can stay from one frame to the next.

use super::lamps::{LampView, MapJobs};
use super::pipelines::DrawUniform3d;
use bytemuck::Zeroable;
use render_core::frame3d::Frame3d;

impl LampView {
    /// Places what goes into a map relative to its lamp, when all of it can be. Such a map has the same bits in every frame
    /// in which nothing in it moves, whatever the camera does.
    pub fn place_casters(
        &mut self,
        f3d: &Frame3d,
        jobs: &mut [MapJobs],
        draws: &mut Vec<DrawUniform3d>,
    ) {
        // For each draw uniform, the one with the same thing relative to the lamp at hand.
        let (mut moved, mut lamp) = (Vec::new(), usize::MAX);
        for (map, jobs) in self.maps.iter_mut().zip(jobs) {
            if map.lamp != lamp {
                lamp = map.lamp;
                moved.clear();
            }
            let from = self.items[lamp];
            let place = |item: &Option<u32>| f3d.place_from(from, (*item)?);
            let places: Option<Vec<_>> = jobs.items.iter().map(place).collect();
            let Some(places) = places.filter(|_| jobs.billboards.is_empty()) else {
                continue;
            };
            map.matrix = map.from_lamp;
            for (draw, [x, y, z]) in jobs.standing().zip(places) {
                let old = *draw as usize;
                moved.resize(moved.len().max(old + 1), u32::MAX);
                if moved[old] == u32::MAX {
                    moved[old] = draws.len() as u32;
                    let [a, b, c, _] = draws[old].model;
                    draws.push(DrawUniform3d {
                        model: [a, b, c, [x, y, z, 1.0]],
                        ..DrawUniform3d::zeroed()
                    });
                }
                *draw = moved[old];
            }
        }
    }
}
