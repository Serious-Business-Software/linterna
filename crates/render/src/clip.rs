//! Animated GIF clips of captured frames (QW-2). [`GifWriter`] takes one frame at a time, so a long clip never holds
//! more than the frame being encoded.
//!
//! Each frame is quantized to its own 256-colour palette with NeuQuant, which is deterministic: the same frames
//! always give the same bytes. Frames are drawn opaque (alpha is forced to 255), each covering the whole image.

use crate::readback::RgbaImage;
use std::io::Write;

/// The shortest frame delay written, in hundredths of a second. Browsers play 0 and 1 as about 10.
pub const MIN_DELAY_CS: u16 = 2;
/// NeuQuant's speed: 1 is the slowest and best, 30 the fastest.
const QUANT_SPEED: i32 = 10;

/// Writes an animated GIF frame by frame.
pub struct GifWriter<W: Write> {
    encoder: gif::Encoder<W>,
    size: [u16; 2],
    frames: u32,
}

impl<W: Write> GifWriter<W> {
    /// Starts a GIF of `width` by `height` pixels (1 to 65535 each) on `out`, looping forever when `repeat`.
    pub fn new(out: W, width: u32, height: u32, repeat: bool) -> anyhow::Result<GifWriter<W>> {
        let side = |v: u32| u16::try_from(v).ok().filter(|v| *v > 0);
        let (Some(w), Some(h)) = (side(width), side(height)) else {
            anyhow::bail!("a GIF is 1 to 65535 pixels on each side, not {width}x{height}");
        };
        let mut encoder = gif::Encoder::new(out, w, h, &[])?;
        if repeat {
            encoder.set_repeat(gif::Repeat::Infinite)?;
        }
        Ok(GifWriter {
            encoder,
            size: [w, h],
            frames: 0,
        })
    }

    /// Appends `frame`, shown for `delay_cs` hundredths of a second (at least [`MIN_DELAY_CS`]). The frame must be
    /// the GIF's size.
    pub fn push(&mut self, frame: &RgbaImage, delay_cs: u16) -> anyhow::Result<()> {
        let [w, h] = self.size;
        anyhow::ensure!(
            [frame.width, frame.height] == [u32::from(w), u32::from(h)],
            "frame {} is {}x{}, the clip is {w}x{h}",
            self.frames,
            frame.width,
            frame.height
        );
        anyhow::ensure!(
            frame.pixels.len() == usize::from(w) * usize::from(h) * 4,
            "frame {} has {} bytes, not {}",
            self.frames,
            frame.pixels.len(),
            usize::from(w) * usize::from(h) * 4
        );
        let mut pixels = frame.pixels.clone();
        pixels.chunks_exact_mut(4).for_each(|p| p[3] = 255);
        let mut out = gif::Frame::from_rgba_speed(w, h, &mut pixels, QUANT_SPEED);
        out.delay = delay_cs.max(MIN_DELAY_CS);
        self.encoder.write_frame(&out)?;
        self.frames += 1;
        Ok(())
    }

    /// Frames written so far.
    pub fn frames(&self) -> u32 {
        self.frames
    }

    /// Ends the GIF and returns the output. A GIF with no frames is an error.
    pub fn finish(self) -> anyhow::Result<W> {
        anyhow::ensure!(self.frames > 0, "a clip needs at least one frame");
        Ok(self.encoder.into_inner()?)
    }
}

/// The delay of frame `n` (from 0) of a clip that shows every `every`th tick at `tick_rate` ticks a second, in
/// hundredths of a second. Each frame ends at its tick's time rounded to the nearest hundredth, so rounding never
/// adds up over a clip: 60 Hz with `every` 2 gives 3, 4, 3, 3, 4, 3, ... Floored to [`MIN_DELAY_CS`], so `every` 1
/// at 60 Hz plays at 50 frames a second.
pub fn frame_delay_cs(n: u32, every: u32, tick_rate: u32) -> u16 {
    let rate = u64::from(tick_rate.max(1));
    let end = |k: u64| (k * u64::from(every) * 100 + rate / 2) / rate;
    let cs = end(u64::from(n) + 1) - end(u64::from(n));
    u16::try_from(cs).unwrap_or(u16::MAX).max(MIN_DELAY_CS)
}

/// `frames` as one GIF, each shown for `delay_cs`, looping forever.
pub fn encode_gif(frames: &[RgbaImage], delay_cs: u16) -> anyhow::Result<Vec<u8>> {
    let first = frames
        .first()
        .ok_or_else(|| anyhow::anyhow!("a clip needs at least one frame"))?;
    let mut writer = GifWriter::new(Vec::new(), first.width, first.height, true)?;
    for frame in frames {
        writer.push(frame, delay_cs)?;
    }
    writer.finish()
}
