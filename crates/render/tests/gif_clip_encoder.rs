//! QW-2a: animated GIF clips from captured frames, written one frame at a time.

use render::clip::{GifWriter, MIN_DELAY_CS, encode_gif, frame_delay_cs};
use render::readback::RgbaImage;

/// A `w` by `h` frame, blue, with a red column at `x`.
fn frame(w: u32, h: u32, x: u32) -> RgbaImage {
    let mut pixels = Vec::new();
    for _ in 0..h {
        for col in 0..w {
            pixels.extend_from_slice(if col == x {
                &[255, 0, 0, 255]
            } else {
                &[0, 0, 255, 255]
            });
        }
    }
    RgbaImage {
        width: w,
        height: h,
        pixels,
    }
}

fn decode(bytes: &[u8]) -> Vec<(u16, u16, u16, Vec<u8>)> {
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::RGBA);
    let mut decoder = options.read_info(bytes).expect("a GIF");
    let mut frames = Vec::new();
    while let Some(f) = decoder.read_next_frame().expect("a frame") {
        frames.push((f.width, f.height, f.delay, f.buffer.to_vec()));
    }
    frames
}

#[test]
fn frames_decode_back_with_their_size_and_delay() {
    let frames: Vec<_> = (0..3).map(|x| frame(16, 8, x * 4)).collect();
    let bytes = encode_gif(&frames, 5).unwrap();
    assert!(bytes.starts_with(b"GIF89a"));
    let decoded = decode(&bytes);
    assert_eq!(decoded.len(), 3);
    for (n, (w, h, delay, rgba)) in decoded.iter().enumerate() {
        assert_eq!((*w, *h, *delay), (16, 8, 5));
        let red = |x: usize| rgba[x * 4] > 200 && rgba[x * 4 + 2] < 50;
        assert!(red(n * 4), "frame {n} has its red column at {}", n * 4);
        assert!(!red(n * 4 + 1));
        assert!(
            rgba.chunks_exact(4).all(|p| p[3] == 255),
            "frames are opaque"
        );
    }
}

#[test]
fn the_same_frames_give_the_same_bytes() {
    let frames: Vec<_> = (0..4).map(|x| frame(20, 10, x)).collect();
    assert_eq!(
        encode_gif(&frames, 3).unwrap(),
        encode_gif(&frames, 3).unwrap()
    );
}

#[test]
fn transparent_pixels_are_made_opaque() {
    let mut clear = frame(4, 4, 0);
    clear.pixels.chunks_exact_mut(4).for_each(|p| p[3] = 0);
    let decoded = decode(&encode_gif(&[clear], 4).unwrap());
    assert!(decoded[0].3.chunks_exact(4).all(|p| p[3] == 255));
}

#[test]
fn the_writer_streams_and_checks_each_frame() {
    let mut writer = GifWriter::new(Vec::new(), 8, 8, false).unwrap();
    writer.push(&frame(8, 8, 1), 0).unwrap();
    let err = writer.push(&frame(9, 8, 1), 4).unwrap_err().to_string();
    assert!(err.contains("9x8") && err.contains("8x8"), "{err}");
    assert_eq!(writer.frames(), 1);
    let bytes = writer.finish().unwrap();
    assert_eq!(decode(&bytes)[0].2, MIN_DELAY_CS, "a short delay is raised");

    let empty = GifWriter::new(Vec::new(), 8, 8, true).unwrap();
    assert!(empty.finish().is_err());
    assert!(GifWriter::new(Vec::new(), 0, 8, true).is_err());
    assert!(GifWriter::new(Vec::new(), 70_000, 8, true).is_err());
    assert!(encode_gif(&[], 4).is_err());
}

#[test]
fn delays_keep_the_clip_length_exact() {
    let delays: Vec<_> = (0..6).map(|n| frame_delay_cs(n, 2, 60)).collect();
    assert_eq!(delays, [3, 4, 3, 3, 4, 3]);
    assert_eq!(
        delays.iter().map(|d| u32::from(*d)).sum::<u32>(),
        20,
        "12 ticks at 60 Hz"
    );
    assert_eq!(
        frame_delay_cs(0, 1, 60),
        MIN_DELAY_CS,
        "every tick at 60 Hz is floored"
    );
    assert_eq!(frame_delay_cs(0, 30, 30), 100);
    assert_eq!(
        frame_delay_cs(0, 1, 0),
        100,
        "a zero rate counts as one tick a second"
    );
}
