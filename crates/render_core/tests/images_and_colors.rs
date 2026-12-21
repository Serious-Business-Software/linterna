//! The plain values every renderer shares: images, the clear colour and the palette, with no graphics library.

use game::{Color, Rgba};
use render_core::image::RgbaImage;
use render_core::palette::{
    CLEAR_COLOR, clear_color, palette_linear, palette_tint, srgb_to_linear,
};

#[test]
fn an_image_survives_its_png() {
    let pixels: Vec<u8> = (0..24).map(|n| n * 10).collect();
    let image = RgbaImage {
        width: 3,
        height: 2,
        pixels: pixels.clone(),
    };
    assert_eq!(image.pixel(1, 1), [160, 170, 180, 190]);
    let bytes = image.png_bytes().unwrap();
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .unwrap();
    let mut out = vec![0; reader.output_buffer_size()];
    reader.next_frame(&mut out).unwrap();
    assert_eq!(out, pixels);
}

#[test]
fn colours_are_linear_and_white_is_one() {
    assert_eq!(srgb_to_linear(0), 0.0);
    assert_eq!(srgb_to_linear(255), 1.0);
    assert!((srgb_to_linear(188) - 0.502_886_5).abs() < 1e-5);
    assert_eq!(clear_color(None), CLEAR_COLOR);
    assert_eq!(clear_color(Some(Color::White)), [1.0; 4]);
    let custom = Rgba::new(255, 0, 0, 255);
    assert_eq!(clear_color(Some(Color::Rgba(custom))), [1.0, 0.0, 0.0, 1.0]);
}

#[test]
fn a_custom_colour_packs_the_nearest_palette_entry() {
    let white = palette_tint(Color::White);
    assert_eq!(palette_linear()[usize::from(white)], [1.0; 4]);
    let near = Color::Rgba(Rgba::new(254, 254, 254, 255));
    assert_eq!(palette_tint(near), white);
    assert_eq!(palette_tint(Color::Rgba(Rgba::new(254, 254, 254, 0))), 0);
}
