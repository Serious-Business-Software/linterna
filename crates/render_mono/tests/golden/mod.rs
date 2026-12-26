//! Pictures kept beside the tests and compared pixel for pixel. `RENDER_MONO_GOLDEN=write` writes them again; look at
//! them before keeping them.

use render_mono::Frame;
use std::io::BufWriter;
use std::path::PathBuf;

fn path(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    folder.join(format!("{name}.png"))
}

/// The rows without the padding, as a one-bit PNG has them.
fn packed(frame: &Frame) -> Vec<u8> {
    let [w, h] = frame.size();
    let bytes = usize::from(w).div_ceil(8);
    (0..h)
        .flat_map(|y| frame.row(y)[..bytes].to_vec())
        .collect()
}

pub fn check(name: &str, frame: &Frame) {
    let [w, h] = frame.size().map(u32::from);
    let got = packed(frame);
    if std::env::var("RENDER_MONO_GOLDEN").is_ok_and(|v| v == "write") {
        let file = BufWriter::new(std::fs::File::create(path(name)).unwrap());
        let mut png = png::Encoder::new(file, w, h);
        png.set_color(png::ColorType::Grayscale);
        png.set_depth(png::BitDepth::One);
        png.write_header().unwrap().write_image_data(&got).unwrap();
        return;
    }
    let file = std::fs::File::open(path(name)).unwrap();
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut want = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut want).unwrap();
    assert_eq!((info.width, info.height), (w, h), "{name}");
    let off: u32 = got
        .iter()
        .zip(&want)
        .map(|(a, b)| (a ^ b).count_ones())
        .sum();
    assert_eq!(
        off, 0,
        "{name}: {off} pixels are not as in tests/golden/{name}.png"
    );
}
