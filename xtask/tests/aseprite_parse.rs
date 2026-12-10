//! Aseprite headers, frames, layers and tags, read from files Aseprite itself wrote (lane Q-2).

use xtask::aseprite::{Depth, Direction, LayerKind, parse};

fn fixture(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/tests/data/aseprite/{name}.aseprite.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    let hex: Vec<u8> = std::fs::read(path)
        .unwrap()
        .into_iter()
        .filter(u8::is_ascii_hexdigit)
        .collect();
    hex.chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

#[test]
fn the_rgba_fixture_has_its_canvas_frame_durations_layers_and_tags() {
    let ase = parse(&fixture("rgba")).unwrap();
    assert_eq!((ase.width, ase.height, ase.depth), (4, 3, Depth::Rgba));
    let durations: Vec<u16> = ase.frames.iter().map(|f| f.duration_ms).collect();
    assert_eq!(durations, [100, 150, 80]);
    let layers: Vec<(&str, LayerKind, bool, u16, u8)> = ase
        .layers
        .iter()
        .map(|l| (l.name.as_str(), l.kind, l.visible, l.child_level, l.opacity))
        .collect();
    assert_eq!(
        layers,
        [
            ("back", LayerKind::Image, true, 0, 255),
            ("mid", LayerKind::Image, true, 0, 128),
            ("hidden", LayerKind::Image, false, 0, 255),
            // Aseprite 1.3 writes a group's opacity as 0; flattening ignores group opacity.
            ("fx", LayerKind::Group, false, 0, 0),
            ("spark", LayerKind::Image, true, 1, 255),
            ("top", LayerKind::Image, true, 0, 255),
        ]
    );
    assert!(
        ase.layers
            .iter()
            .all(|l| l.blend_mode == 0 && !l.background)
    );
    let mut tags: Vec<(&str, u16, u16, Direction)> = ase
        .tags
        .iter()
        .map(|t| (t.name.as_str(), t.from, t.to, t.direction))
        .collect();
    tags.sort_by_key(|t| t.0);
    assert_eq!(
        tags,
        [
            ("Hit Back", 1, 2, Direction::Reverse),
            ("bounce", 0, 2, Direction::PingPong),
            ("bounce_back", 1, 2, Direction::PingPongReverse),
            ("rewind", 0, 2, Direction::Reverse),
            ("walk", 0, 1, Direction::Forward),
        ]
    );
    let repeats: Vec<u16> = ase.tags.iter().map(|t| t.repeat).collect();
    assert_eq!(repeats, [0, 0, 0, 0, 1]);
}

#[test]
fn indexed_and_grayscale_fixtures_report_their_depth() {
    let indexed = parse(&fixture("indexed")).unwrap();
    assert_eq!(
        (indexed.width, indexed.height, indexed.depth),
        (3, 2, Depth::Indexed)
    );
    assert_eq!(indexed.transparent_index, 0);
    assert!(indexed.layers[0].background && !indexed.layers[1].background);
    assert_eq!(indexed.layers[1].name, "fg");
    let gray = parse(&fixture("gray")).unwrap();
    assert_eq!(
        (gray.width, gray.height, gray.depth),
        (2, 2, Depth::Grayscale)
    );
    assert_eq!(gray.frames.len(), 1);
    assert!(gray.tags.is_empty());
}

#[test]
fn bad_headers_are_clear_errors() {
    let good = fixture("gray");
    let error = |bytes: &[u8]| format!("{:#}", parse(bytes).unwrap_err());
    assert!(
        error(&good[..10]).contains("truncated"),
        "{}",
        error(&good[..10])
    );
    assert!(error(&good[..200]).contains("truncated"));
    let mut magic = good.clone();
    magic[4] = 0;
    assert!(error(&magic).contains("magic"));
    let mut depth = good.clone();
    depth[12] = 24;
    assert!(error(&depth).contains("colour depth 24"));
    let mut wide = good.clone();
    wide[8..10].copy_from_slice(&5000u16.to_le_bytes());
    assert!(error(&wide).contains("canvas width 5000"));
    let mut frames = good.clone();
    frames[6..8].copy_from_slice(&0u16.to_le_bytes());
    assert!(error(&frames).contains("no frames"));
    let mut frame_magic = good.clone();
    frame_magic[132] = 0;
    assert!(error(&frame_magic).contains("frame magic"));
}
