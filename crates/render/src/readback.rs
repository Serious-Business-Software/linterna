//! Copying a rendered texture back to the CPU as tightly packed RGBA bytes.

use crate::gpu::Gpu;
use anyhow::Context;
pub use render_core::image::RgbaImage;

/// Rows in a texture-to-buffer copy must start on 256-byte boundaries.
const ROW_ALIGN: u32 = 256;

/// A staging buffer sized for one texture: record the copy into an encoder, submit, then call `finish`.
pub struct Readback {
    buffer: wgpu::Buffer,
    size: [u32; 2],
    bytes_per_row: u32,
}

pub(crate) type Mapping = std::sync::mpsc::Receiver<Result<(), wgpu::BufferAsyncError>>;

impl Readback {
    pub fn new(gpu: &Gpu, size: [u32; 2]) -> Readback {
        let bytes_per_row = (size[0] * 4).div_ceil(ROW_ALIGN) * ROW_ALIGN;
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: u64::from(bytes_per_row) * u64::from(size[1]),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Readback {
            buffer,
            size,
            bytes_per_row,
        }
    }

    /// Records the copy of `texture` (an RGBA8 texture of this readback's size) into `encoder`.
    pub fn encode_copy(&self, encoder: &mut wgpu::CommandEncoder, texture: &wgpu::Texture) {
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &self.buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.bytes_per_row),
                    rows_per_image: Some(self.size[1]),
                },
            },
            wgpu::Extent3d {
                width: self.size[0],
                height: self.size[1],
                depth_or_array_layers: 1,
            },
        );
    }

    /// Waits for the submitted copy and returns the pixels with the row padding removed.
    pub fn finish(mut self, gpu: &Gpu) -> anyhow::Result<RgbaImage> {
        self.read(gpu)
    }

    pub(crate) fn read(&mut self, gpu: &Gpu) -> anyhow::Result<RgbaImage> {
        let rx = self.map();
        self.collect(gpu, None, rx)
    }

    pub(crate) fn map(&self) -> Mapping {
        let slice = self.buffer.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        rx
    }

    pub(crate) fn collect(
        &mut self,
        gpu: &Gpu,
        submission_index: Option<wgpu::SubmissionIndex>,
        rx: Mapping,
    ) -> anyhow::Result<RgbaImage> {
        #[cfg(feature = "crowd-profile")]
        let start = std::time::Instant::now();
        gpu.device.poll(wgpu::PollType::Wait {
            submission_index,
            timeout: None,
        })?;
        rx.recv().context("readback callback never ran")??;
        #[cfg(feature = "crowd-profile")]
        crate::crowd_profile::record(|c| {
            c.wait_us += start.elapsed().as_secs_f64() * 1e6;
        });
        let data = self.buffer.slice(..).get_mapped_range()?;
        let row = (self.size[0] * 4) as usize;
        let mut pixels = Vec::with_capacity(row * self.size[1] as usize);
        for y in 0..self.size[1] as usize {
            let start = y * self.bytes_per_row as usize;
            pixels.extend_from_slice(&data[start..start + row]);
        }
        drop(data);
        self.buffer.unmap();
        Ok(RgbaImage {
            width: self.size[0],
            height: self.size[1],
            pixels,
        })
    }
}
