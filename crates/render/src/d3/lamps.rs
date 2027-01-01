//! Shadows from point and spot lights (`game::d3::LampShadows3d`): one depth texture that holds the maps of every lamp
//! that casts.

use super::pipelines::depth_map;
use crate::gpu::Gpu;
use game::d3::{DrawList3d, Lighting3d};
use wgpu::{Buffer, BufferUsages, TextureView};

/// The matrix, the place in the atlas and the size of a texel of 8 lamps with 6 maps each.
const FACES_BYTES: u64 = 48 * 96;

/// The light setting that a scene is drawn with. Lamp shadows need the shaders of one, so they bring the least.
pub(super) fn lighting_of(list: &DrawList3d) -> Option<Lighting3d> {
    let least = list.lamp_shadows().map(|_| Lighting3d::LIGHTS_ONLY);
    list.lighting().or(least)
}

/// What the shaders read the maps from. Without lamp shadows there is one texel and no light names a map.
pub(super) struct LampMaps {
    pub atlas: TextureView,
    pub faces: Buffer,
}

impl LampMaps {
    pub(super) fn none(gpu: &Gpu) -> LampMaps {
        LampMaps {
            atlas: depth_map(gpu, "d3_lamp_shadows", [1, 1]).create_view(&Default::default()),
            faces: gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("d3_lamp_shadows"),
                size: FACES_BYTES,
                usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
        }
    }
}
