//! CL contract test 9: an image names its normal map, a PNG with `normal` or Aseprite layers with `normal_layers`,
//! and it is packed as image `<name>#normal` with the same frames, after every ordinary image and without a
//! `sprites.rs` constant; the colour image leaves its normal layers out; a size mismatch, a missing file and an
//! unknown layer are errors naming the image; and a manifest without normal maps packs as before.

use xtask::aseprite::{Layers, flatten_layers, parse};
use xtask::assets::{Packed, Rgba, pack_game, png_bytes, rust_table};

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

/// A `w` by `h` image whose pixel `(x, y)` is `f(x, y)`.
fn image(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> Rgba {
    let mut img = Rgba::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let at = ((y * w + x) * 4) as usize;
            img.px[at..at + 4].copy_from_slice(&f(x, y));
        }
    }
    img
}

/// A game directory of its own (per call, so parallel tests never share one) with the fixtures and `manifest`.
fn game(tag: &str, manifest: &str) -> std::path::PathBuf {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "linterna-normal-manifest-{tag}-{}-{n}",
        std::process::id()
    ));
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("hero.aseprite"), fixture("rgba")).unwrap();
    let strip = image(8, 4, |x, _| [x as u8 * 30, 10, 20, 255]);
    let normal = image(8, 4, |x, y| [128, 128 + x as u8, 200 + y as u8, 255]);
    let small = image(6, 4, |_, _| [128, 128, 255, 255]);
    for (name, img) in [
        ("strip.png", strip),
        ("strip_n.png", normal),
        ("small_n.png", small),
    ] {
        std::fs::write(root.join(name), png_bytes(&img).unwrap()).unwrap();
    }
    std::fs::write(root.join("assets.json"), manifest).unwrap();
    root
}

fn pack(tag: &str, manifest: &str) -> anyhow::Result<Packed> {
    let root = game(tag, manifest);
    let packed = pack_game(&root);
    std::fs::remove_dir_all(&root).unwrap();
    packed
}

/// The pixels of sprite `name`'s frame `i` as packed.
fn frame(packed: &Packed, name: &str, i: u32) -> Rgba {
    let sprite = packed.sprites.iter().find(|s| s.0 == name).unwrap();
    let [page, x, y, w, h] = packed.rects[(sprite.1 + i) as usize];
    let page = &packed.pages[page as usize];
    image(w, h, |col, row| {
        let at = (((y + row) * page.w + x + col) * 4) as usize;
        page.px[at..at + 4].try_into().unwrap()
    })
}

fn frames_of(packed: &Packed, name: &str) -> u32 {
    packed.sprites.iter().find(|s| s.0 == name).unwrap().2
}

#[test]
fn a_png_normal_map_packs_as_name_hash_normal_with_the_same_frames() {
    let packed = pack(
        "png",
        r#"{"images": {
            "strip": {"path": "strip.png", "frame": [4, 4], "normal": "strip_n.png"},
            "whole": {"path": "strip.png", "normal": "strip_n.png"},
            "plain": "strip.png"
        }}"#,
    )
    .unwrap();
    assert_eq!(frames_of(&packed, "strip"), 2);
    assert_eq!(frames_of(&packed, "strip#normal"), 2);
    assert_eq!(frames_of(&packed, "whole#normal"), 1);
    assert!(packed.sprites.iter().all(|s| s.0 != "plain#normal"));
    let want = image(4, 4, |x, y| [128, 128 + 4 + x as u8, 200 + y as u8, 255]);
    assert_eq!(frame(&packed, "strip#normal", 1).px, want.px);
    // Normal maps come after every ordinary image, so ordinary images keep their indices.
    let names: Vec<&str> = packed.sprites.iter().map(|s| s.0.as_str()).collect();
    assert_eq!(
        names,
        ["plain", "strip", "whole", "strip#normal", "whole#normal"]
    );
    let table = rust_table(&packed);
    assert!(
        table.contains("AtlasSprite::new(\"strip#normal\", "),
        "{table}"
    );
    assert!(
        !table.contains("NORMAL"),
        "no constant for a normal map: {table}"
    );
}

#[test]
fn aseprite_normal_layers_pack_as_the_normal_map_and_leave_the_colour_image() {
    let packed = pack(
        "ase",
        r#"{"images": {"hero": {"path": "hero.aseprite", "normal_layers": ["top"]}}}"#,
    )
    .unwrap();
    let ase = parse(&fixture("rgba")).unwrap();
    let colour = flatten_layers(&ase, &Layers::Hide(vec!["top".into()])).unwrap();
    let normal = flatten_layers(&ase, &Layers::Only(vec!["top".into()])).unwrap();
    assert_eq!(frames_of(&packed, "hero#normal"), colour.len() as u32);
    for i in 0..colour.len() {
        assert_eq!(
            frame(&packed, "hero", i as u32).px,
            colour[i].px,
            "colour frame {i}"
        );
        assert_eq!(
            frame(&packed, "hero#normal", i as u32).px,
            normal[i].px,
            "normal frame {i}"
        );
    }
    // A hidden layer may be the normal map; `layers` and `normal_layers` together pick both.
    let packed = pack(
        "ase-hidden",
        r#"{"images": {"hero": {"path": "hero.aseprite", "layers": ["mid"], "normal_layers": ["hidden"]}}}"#,
    )
    .unwrap();
    let hidden = frame(&packed, "hero#normal", 0);
    assert!(
        hidden.px.chunks(4).all(|p| p == [9, 9, 9, 255]),
        "only the hidden layer"
    );
    let mid = flatten_layers(&ase, &Layers::Only(vec!["mid".into()])).unwrap();
    assert_eq!(frame(&packed, "hero", 0).px, mid[0].px);
}

#[test]
fn normal_map_errors_name_the_image() {
    let cases = [
        (
            r#"{"images": {"strip": {"path": "strip.png", "normal": "small_n.png"}}}"#,
            "normal map 6x4 does not match the image's 8x4",
        ),
        (
            r#"{"images": {"strip": {"path": "strip.png", "normal": "gone.png"}}}"#,
            "gone.png",
        ),
        (
            r#"{"images": {"hero": {"path": "hero.aseprite", "normal_layers": ["nope"]}}}"#,
            "no layer \"nope\"",
        ),
        (
            r#"{"images": {"hero": {"path": "hero.aseprite", "layers": ["top"], "normal_layers": ["top"]}}}"#,
            "top",
        ),
        (
            r#"{"images": {"hero": {"path": "hero.aseprite", "normal": "strip_n.png"}}}"#,
            "normal",
        ),
        (
            r#"{"images": {"strip": {"path": "strip.png", "normal_layers": ["top"]}}}"#,
            "strip",
        ),
    ];
    for (i, (manifest, says)) in cases.into_iter().enumerate() {
        let error = format!("{:#}", pack(&format!("bad{i}"), manifest).unwrap_err());
        let image = if manifest.contains("\"hero\"") {
            "hero"
        } else {
            "strip"
        };
        assert!(error.contains(says), "{manifest}: {error}");
        assert!(
            error.contains(&format!("image {image}")),
            "{manifest}: {error}"
        );
    }
}

#[test]
fn manifests_without_normal_maps_pack_as_before() {
    let plain = pack(
        "plain",
        r#"{"images": {"strip": {"path": "strip.png", "frame": [4, 4]}, "hero": "hero.aseprite"}}"#,
    )
    .unwrap();
    assert!(plain.sprites.iter().all(|s| !s.0.contains('#')));
    // `{"path", "hide_layers": []}` is still refused, as before.
    let error = pack(
        "empty-hide",
        r#"{"images": {"hero": {"path": "hero.aseprite", "hide_layers": []}}}"#,
    )
    .unwrap_err();
    assert!(
        format!("{error:#}").contains("name one of layers and hide_layers"),
        "{error:#}"
    );
    // A path-only object is the plain string form.
    let object = pack(
        "object",
        r#"{"images": {"hero": {"path": "hero.aseprite"}}}"#,
    )
    .unwrap();
    let string = pack("string", r#"{"images": {"hero": "hero.aseprite"}}"#).unwrap();
    assert_eq!(object.sprites, string.sprites);
    assert_eq!(object.rects, string.rects);
}
