//! Flattened Aseprite frames match the frames Aseprite itself exports (lane Q-2).

use xtask::aseprite::{flatten, parse};
use xtask::assets::read_png;

fn data(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/aseprite")
        .join(name)
}

fn fixture(name: &str) -> Vec<u8> {
    let hex: Vec<u8> = std::fs::read(data(&format!("{name}.aseprite.txt")))
        .unwrap()
        .into_iter()
        .filter(u8::is_ascii_hexdigit)
        .collect();
    hex.chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

/// Aseprite's export of frame `i`, with fully transparent pixels made `[0, 0, 0, 0]`.
fn exported(name: &str, i: usize) -> Vec<u8> {
    let mut img = read_png(&data(&format!("{name}-{i}.png"))).unwrap();
    for p in img.px.chunks_mut(4) {
        if p[3] == 0 {
            p.copy_from_slice(&[0; 4]);
        }
    }
    img.px
}

#[test]
fn every_fixture_frame_matches_aseprites_own_export() {
    for (name, frames) in [("rgba", 3), ("indexed", 1), ("gray", 1)] {
        let ase = parse(&fixture(name)).unwrap();
        let flat = flatten(&ase).unwrap();
        assert_eq!(flat.len(), frames);
        for (i, img) in flat.iter().enumerate() {
            assert_eq!(
                (img.w, img.h),
                (u32::from(ase.width), u32::from(ase.height))
            );
            assert_eq!(img.px, exported(name, i), "{name} frame {i}");
        }
    }
}

#[test]
fn hidden_layers_and_hidden_groups_are_left_out_and_opacity_applies() {
    let flat = flatten(&parse(&fixture("rgba")).unwrap()).unwrap();
    // The hidden layer (frame 0) and the hidden group's layer (frame 1) cover the canvas in grey 9; neither shows.
    assert!(
        flat.iter()
            .all(|f| f.px.chunks(4).all(|p| p != [9, 9, 9, 255]))
    );
    // Frame 0 at (1, 0): the half-opaque red of `mid` over the blue-ish back pixel (40, 0, 200). The source alpha
    // is 255 * 128 / 255 = 128, so red is 40 + 215 * 128 / 255 = 147 and blue 200 - 200 * 128 / 255 = 100.
    assert_eq!(flat[0].px[4..8], [147, 0, 100, 255]);
    // The back layer's transparent corner stays transparent where nothing is drawn over it.
    assert_eq!(flat[0].px[44..48], [0, 0, 0, 0]);
}

#[test]
fn indexed_transparency_skips_only_non_background_layers() {
    let flat = flatten(&parse(&fixture("indexed")).unwrap()).unwrap();
    // Index 0 on the background is its opaque palette colour; on `fg` it lets the background through.
    assert_eq!(flat[0].px[0..4], [10, 20, 30, 255]);
    assert_eq!(flat[0].px[8..12], [0, 0, 255, 255]);
    assert_eq!(flat[0].px[16..20], [0, 0, 255, 255]);
}
