//! Copying a rendered texture back to the CPU as tightly packed RGBA bytes, and writing PNG files.

use crate::gpu::Gpu;
use anyhow::Context;
use std::path::Path;

/// Rows in a texture-to-buffer copy must start on 256-byte boundaries.
const ROW_ALIGN: u32 = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    /// `width * height * 4` bytes, row by row from the top.
    pub pixels: Vec<u8>,
}

impl RgbaImage {
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        [
            self.pixels[i],
            self.pixels[i + 1],
            self.pixels[i + 2],
            self.pixels[i + 3],
        ]
    }

    pub fn write_png(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let file = std::io::BufWriter::new(std::fs::File::create(path)?);
        self.encode_png(file)
    }

    /// Writes the image as an opaque RGB PNG (no alpha channel, as the App Store requires), creating its folder.
    pub fn write_png_opaque(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let file = std::io::BufWriter::new(std::fs::File::create(path)?);
        let mut encoder = png::Encoder::new(file, self.width, self.height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let rgb: Vec<u8> = self
            .pixels
            .chunks_exact(4)
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect();
        encoder.write_header()?.write_image_data(&rgb)?;
        Ok(())
    }

    /// The image encoded as a PNG file's bytes.
    pub fn png_bytes(&self) -> anyhow::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.encode_png(&mut bytes)?;
        Ok(bytes)
    }

    fn encode_png(&self, out: impl std::io::Write) -> anyhow::Result<()> {
        let mut encoder = png::Encoder::new(out, self.width, self.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(&self.pixels)?;
        Ok(())
    }
}

/// A staging buffer sized for one texture: record the copy into an encoder, submit, then call `finish`.
pub struct Readback {
    buffer: wgpu::Buffer,
    size: [u32; 2],
    bytes_per_row: u32,
}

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
    pub fn finish(self, gpu: &Gpu) -> anyhow::Result<RgbaImage> {
        let slice = self.buffer.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
        rx.recv().context("readback callback never ran")??;
        let data = slice.get_mapped_range()?;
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
