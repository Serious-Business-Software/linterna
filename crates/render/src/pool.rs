//! The composer's texture pool: `OFFSCREEN_FORMAT` textures it draws targets into, kept between frames and handed
//! out again by exact size. A texture taken in one frame is not handed out again until `recycle` starts the next.

use crate::gpu::Gpu;
use crate::pipeline::OFFSCREEN_FORMAT;

/// A pooled texture of `size` pixels, renderable, sampleable and a copy source and destination, so a pass can draw
/// into it, sample it, or copy a rectangle of the scene in and out (a camera's post chain runs on such a copy).
#[derive(Clone, Debug)]
pub struct Slot {
    pub size: [u32; 2],
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
}

#[derive(Default)]
pub struct Pool {
    free: Vec<Slot>,
    used: Vec<Slot>,
}

impl Pool {
    /// A texture of exactly `size`, one freed by an earlier frame when there is one. Its contents are undefined.
    pub fn take(&mut self, gpu: &Gpu, size: [u32; 2]) -> Slot {
        self.take_as(gpu, size, OFFSCREEN_FORMAT)
    }

    /// `take` in another renderable, filterable `format`, such as `Rgba16Float` for a post chain's steps.
    pub fn take_as(&mut self, gpu: &Gpu, size: [u32; 2], format: wgpu::TextureFormat) -> Slot {
        let fits = |s: &Slot| s.size == size && s.texture.format() == format;
        let slot = match self.free.iter().position(fits) {
            Some(i) => self.free.swap_remove(i),
            None => slot_as(gpu, size, format),
        };
        self.used.push(slot.clone());
        slot
    }

    /// Frees every texture taken since the last call, for the next frame.
    pub fn recycle(&mut self) {
        self.free.append(&mut self.used);
    }
}

/// A new texture of `size` pixels with the pool's format and uses.
pub fn slot(gpu: &Gpu, size: [u32; 2]) -> Slot {
    slot_as(gpu, size, OFFSCREEN_FORMAT)
}

/// `slot` in `format`.
pub fn slot_as(gpu: &Gpu, size: [u32; 2], format: wgpu::TextureFormat) -> Slot {
    use wgpu::TextureUsages as U;
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("composer"),
        size: extent(size),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: U::RENDER_ATTACHMENT | U::TEXTURE_BINDING | U::COPY_SRC | U::COPY_DST,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    Slot {
        size,
        texture,
        view,
    }
}

/// Records a copy of `rect` (`[x, y, w, h]`) of `from` to the same size at `to_xy` of `to`.
pub fn copy_rect(
    encoder: &mut wgpu::CommandEncoder,
    from: &Slot,
    rect: [u32; 4],
    to: &Slot,
    to_xy: [u32; 2],
) {
    let (src, dst) = (at(from, [rect[0], rect[1]]), at(to, to_xy));
    encoder.copy_texture_to_texture(src, dst, extent([rect[2], rect[3]]));
}

fn at(s: &Slot, [x, y]: [u32; 2]) -> wgpu::TexelCopyTextureInfo<'_> {
    wgpu::TexelCopyTextureInfo {
        texture: &s.texture,
        mip_level: 0,
        origin: wgpu::Origin3d { x, y, z: 0 },
        aspect: wgpu::TextureAspect::All,
    }
}

fn extent(size: [u32; 2]) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: size[0],
        height: size[1],
        depth_or_array_layers: 1,
    }
}
