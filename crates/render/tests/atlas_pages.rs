//! Atlas pages decode from their PNG bytes and upload as one texture array.

use game::{Atlas, AtlasRect, AtlasSprite};
use render::atlas::{decode_pages, upload};
use render::gpu::Gpu;

static ATLAS: Atlas = Atlas {
    pages: &[
        include_bytes!("data/sprite-atlas.png"),
        include_bytes!("data/sprite-atlas.png"),
    ],
    rects: &[AtlasRect::new(1, 1, 1, 6, 6)],
    sprites: &[AtlasSprite::new("box", 0, 1)],
};

static BROKEN: Atlas = Atlas {
    pages: &[b"not a png"],
    rects: &[],
    sprites: &[],
};

#[test]
fn pages_decode_to_straight_rgba() {
    let pages = decode_pages(&ATLAS).unwrap();
    assert_eq!(pages.len(), 2);
    assert_eq!(pages[1].size, [32, 16]);
    assert_eq!(pages[1].rgba.len(), 32 * 16 * 4);
    let px = |x: usize, y: usize| pages[0].rgba[(y * 32 + x) * 4..][..4].to_vec();
    assert_eq!(px(0, 0), [0, 0, 0, 0], "padding");
    assert_eq!(px(1, 1), [230, 40, 40, 255], "box");
    assert_eq!(
        px(8, 1),
        [255, 255, 255, 128],
        "half: alpha is not premultiplied"
    );
    assert!(decode_pages(&BROKEN).is_err());
}

#[test]
fn uploads_make_an_array_of_at_least_two_layers() {
    let gpu = Gpu::new_headless().expect("gpu");
    for (atlas, layers) in [(Some(&ATLAS), 2), (Some(&BROKEN), 2), (None, 2)] {
        let view = upload(&gpu, atlas);
        assert_eq!(view.texture().depth_or_array_layers(), layers);
    }
    let size = upload(&gpu, Some(&ATLAS)).texture().size();
    assert_eq!([size.width, size.height], [32, 16]);
    assert_eq!(upload(&gpu, None).texture().width(), 1);
}
