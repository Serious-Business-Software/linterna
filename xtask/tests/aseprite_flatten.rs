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

#[test]
fn layers_are_picked_by_name() {
    use xtask::aseprite::{Layers, flatten_layers};
    let ase = parse(&fixture("rgba")).unwrap();
    let names = |n: &[&str]| n.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let grey = |f: &xtask::assets::Rgba| f.px.chunks(4).all(|p| p == [9, 9, 9, 255]);
    // Only the hidden layer: frame 0 is all its grey, and frame 2, where it has no cel, is empty.
    let hidden = flatten_layers(&ase, &Layers::Only(names(&["hidden"]))).unwrap();
    assert!(grey(&hidden[0]));
    assert!(hidden[2].px.iter().all(|&b| b == 0));
    // A named group, hidden in the file, draws its visible layer: the spark's grey in frame 1.
    let fx = flatten_layers(&ase, &Layers::Only(names(&["fx"]))).unwrap();
    assert!(grey(&fx[1]) && !grey(&fx[0]));
    // Hiding `mid` leaves the back's own pixel at (1, 0) in frame 0, where `mid` was drawn over it.
    let plain = flatten(&ase).unwrap();
    let no_mid = flatten_layers(&ase, &Layers::Hide(names(&["mid"]))).unwrap();
    assert_eq!(plain[0].px[4..8], [147, 0, 100, 255]);
    assert_eq!(no_mid[0].px[4..8], [40, 0, 200, 255]);
    assert_eq!(
        no_mid[0].px[0..4],
        plain[0].px[0..4],
        "the rest is untouched"
    );
    assert_eq!(
        flatten_layers(&ase, &Layers::Visible).unwrap()[1].px,
        plain[1].px
    );
    let e = flatten_layers(&ase, &Layers::Hide(names(&["guide"])))
        .unwrap_err()
        .to_string();
    assert!(e.contains("guide") && e.contains("back, mid"), "{e}");
}
