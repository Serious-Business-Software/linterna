//! Aseprite cels (raw, zlib-compressed and linked) and palettes (lane Q-2).

use xtask::aseprite::{CelContent, Depth, parse};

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

/// A one-frame file of the given depth and canvas holding `chunks` (type, data), as the spec lays it out.
fn file(depth: u16, w: u16, h: u16, chunks: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut body = Vec::new();
    for (kind, data) in chunks {
        body.extend((data.len() as u32 + 6).to_le_bytes());
        body.extend(kind.to_le_bytes());
        body.extend(data);
    }
    let mut out = Vec::new();
    out.extend((128 + 16 + body.len() as u32).to_le_bytes());
    out.extend(0xA5E0u16.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(w.to_le_bytes());
    out.extend(h.to_le_bytes());
    out.extend(depth.to_le_bytes());
    out.extend(1u32.to_le_bytes());
    out.extend(100u16.to_le_bytes());
    out.resize(128, 0);
    out.extend((16 + body.len() as u32).to_le_bytes());
    out.extend(0xF1FAu16.to_le_bytes());
    out.extend((chunks.len() as u16).to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out.extend([0, 0]);
    out.extend((chunks.len() as u32).to_le_bytes());
    out.extend(body);
    out
}

fn layer(name: &str) -> (u16, Vec<u8>) {
    let mut d = vec![1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 0, 0, 0];
    d.extend((name.len() as u16).to_le_bytes());
    d.extend(name.as_bytes());
    (0x2004, d)
}

/// A cel on `layer` at (1, -1), opacity 200, of `kind` with `rest` after the common fields.
fn cel(layer: u16, kind: u16, rest: &[u8]) -> (u16, Vec<u8>) {
    let mut d = Vec::new();
    d.extend(layer.to_le_bytes());
    d.extend(1i16.to_le_bytes());
    d.extend((-1i16).to_le_bytes());
    d.push(200);
    d.extend(kind.to_le_bytes());
    d.extend(0i16.to_le_bytes());
    d.extend([0; 5]);
    d.extend(rest);
    (0x2005, d)
}

fn image(content: &CelContent) -> (u16, u16, &[u8]) {
    match content {
        CelContent::Image { w, h, pixels } => (*w, *h, pixels),
        CelContent::Linked(f) => panic!("linked to {f}"),
    }
}

#[test]
fn compressed_cels_inflate_to_the_pixels_aseprite_drew() {
    let ase = parse(&fixture("rgba")).unwrap();
    let back = &ase.frames[0].cels.iter().find(|c| c.layer == 0).unwrap();
    let (w, h, px) = image(&back.content);
    assert_eq!((w, h, back.x, back.y, back.opacity), (4, 3, 0, 0, 255));
    for y in 0..3u8 {
        for x in 0..4u8 {
            let i = 4 * usize::from(y * 4 + x);
            let want = if (x, y) == (3, 2) {
                [0, 0, 0, 0]
            } else {
                [40 * x, 60 * y, 200, 255]
            };
            assert_eq!(px[i..i + 4], want, "pixel {x},{y}");
        }
    }
    let mid = ase.frames[0].cels.iter().find(|c| c.layer == 1).unwrap();
    let (w, h, px) = image(&mid.content);
    assert_eq!((w, h, mid.x, mid.y), (2, 2, 1, 0));
    assert_eq!(
        px,
        [255, 0, 0, 255, 0, 255, 0, 200, 255, 255, 0, 100, 0, 0, 0, 0]
    );
    let top = ase.frames[2].cels.iter().find(|c| c.layer == 5).unwrap();
    assert_eq!((top.x, top.y, top.opacity), (3, 0, 128));
}

#[test]
fn linked_cels_name_the_frame_they_share() {
    let ase = parse(&fixture("rgba")).unwrap();
    let back = ase.frames[1].cels.iter().find(|c| c.layer == 0).unwrap();
    assert_eq!(back.content, CelContent::Linked(0));
}

#[test]
fn indexed_files_read_their_palette_and_index_pixels() {
    let ase = parse(&fixture("indexed")).unwrap();
    assert_eq!(
        ase.palette[..4],
        [
            [10, 20, 30, 255],
            [255, 0, 0, 255],
            [0, 255, 0, 255],
            [0, 0, 255, 255]
        ]
    );
    assert_eq!(ase.palette.len(), 256);
    let bg = ase.frames[0].cels.iter().find(|c| c.layer == 0).unwrap();
    assert_eq!(image(&bg.content), (3, 2, &[0, 1, 2, 3, 0, 1][..]));
    let gray = parse(&fixture("gray")).unwrap();
    let cel = &gray.frames[0].cels[0];
    let (_, _, px) = image(&cel.content);
    assert_eq!(gray.depth, Depth::Grayscale);
    assert_eq!(px.len() % 2, 0);
    assert!(px.chunks(2).any(|p| p == [128, 255]), "{px:?}");
}

#[test]
fn raw_cels_are_read_as_stored() {
    let raw = [2, 0, 1, 0, 9, 8, 7, 6];
    let bytes = file(16, 4, 4, &[layer("a"), cel(0, 0, &raw)]);
    let ase = parse(&bytes).unwrap();
    let cel = &ase.frames[0].cels[0];
    assert_eq!((cel.x, cel.y, cel.opacity, cel.z_index), (1, -1, 200, 0));
    assert_eq!(image(&cel.content), (2, 1, &[9, 8, 7, 6][..]));
    assert_eq!(ase.layers[0].name, "a");
}

#[test]
fn broken_cels_are_clear_errors() {
    let error =
        |chunks: &[(u16, Vec<u8>)]| format!("{:#}", parse(&file(32, 4, 4, chunks)).unwrap_err());
    let short = [1, 0, 1, 0, 1, 2, 3];
    assert!(error(&[layer("a"), cel(0, 0, &short)]).contains("truncated"));
    assert!(error(&[layer("a"), cel(3, 0, &[0, 0, 0, 0])]).contains("missing layer 3"));
    assert!(error(&[layer("a"), cel(0, 1, &[5, 0])]).contains("links layer 0 to frame 5"));
    assert!(error(&[layer("a"), cel(0, 3, &[0; 32])]).contains("cel type 3"));
    let not_zlib = [2, 0, 2, 0, 1, 2, 3, 4];
    assert!(error(&[layer("a"), cel(0, 2, &not_zlib)]).contains("do not inflate"));
    // A 2x2 cel whose data inflates far past its 16 bytes stops at the limit instead of growing.
    let mut bomb = vec![2, 0, 2, 0];
    bomb.extend(miniz_oxide::deflate::compress_to_vec_zlib(&[0; 1 << 20], 6));
    assert!(error(&[layer("a"), cel(0, 2, &bomb)]).contains("do not inflate"));
    let mut short_inflate = vec![2, 0, 2, 0];
    short_inflate.extend(miniz_oxide::deflate::compress_to_vec_zlib(&[0; 15], 6));
    assert!(error(&[layer("a"), cel(0, 2, &short_inflate)]).contains("not 16"));
    let wide = [1, 32, 1, 0];
    assert!(error(&[layer("a"), cel(0, 0, &wide)]).contains("size limit"));
}
