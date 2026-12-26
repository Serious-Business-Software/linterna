//! The renderer's four video textures: one per slot, uploaded when the slot's frame changes.

use crate::gpu::Gpu;
use crate::video::{FrameRgba, MAX_VIDEO_TEXTURES, VideoKey};
use std::sync::Arc;

struct Uploaded {
    key: VideoKey,
    pixels: Arc<Vec<u8>>,
    texture: wgpu::Texture,
    group: wgpu::BindGroup,
}

#[derive(Default)]
pub(crate) struct VideoTextures {
    slots: [Option<Uploaded>; MAX_VIDEO_TEXTURES],
    /// Frames written to a texture since the renderer was made.
    pub(crate) uploads: u64,
    pub(crate) sharp: bool,
}

impl VideoTextures {
    /// Another way of sampling needs new bind groups, so a change empties the slots.
    pub(crate) fn set_sharp(&mut self, sharp: bool) {
        if self.sharp != sharp {
            self.slots = Default::default();
            self.sharp = sharp;
        }
    }

    /// Puts `frames[n]` in slot `n` and empties the slots past them. A slot that already holds that key and
    /// those pixels is left alone; a frame the device cannot hold empties its slot.
    pub(crate) fn set(
        &mut self,
        gpu: &Gpu,
        (layout, sampler): (&wgpu::BindGroupLayout, &wgpu::Sampler),
        frames: &[(VideoKey, FrameRgba)],
    ) {
        for (n, slot) in self.slots.iter_mut().enumerate() {
            let Some((key, frame)) = frames.get(n) else {
                *slot = None;
                continue;
            };
            let held = |u: &Uploaded| u.key == *key && Arc::ptr_eq(&u.pixels, &frame.pixels);
            if slot.as_ref().is_some_and(held) {
                continue;
            }
            let size = wgpu::Extent3d {
                width: u32::from(frame.width),
                height: u32::from(frame.height),
                depth_or_array_layers: 1,
            };
            if size.width.max(size.height) > gpu.device.limits().max_texture_dimension_2d {
                *slot = None;
                continue;
            }
            let (texture, group) = match slot.take() {
                Some(u) if u.texture.size() == size => (u.texture, u.group),
                _ => create(gpu, layout, sampler, size),
            };
            gpu.queue.write_texture(
                texture.as_image_copy(),
                &frame.pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * size.width),
                    rows_per_image: None,
                },
                size,
            );
            self.uploads += 1;
            *slot = Some(Uploaded {
                key: *key,
                pixels: frame.pixels.clone(),
                texture,
                group,
            });
        }
    }

    /// The bind group of the slot holding `key`.
    pub(crate) fn group(&self, key: VideoKey) -> Option<&wgpu::BindGroup> {
        let mut held = self.slots.iter().flatten();
        held.find(|u| u.key == key).map(|u| &u.group)
    }
}

fn create(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    size: wgpu::Extent3d,
) -> (wgpu::Texture, wgpu::BindGroup) {
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("video"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("video"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    });
    (texture, group)
}
