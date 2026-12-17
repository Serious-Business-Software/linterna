//! Image hot reload on the GPU side (QW2-3b): a composer swaps in new bytes for the atlas pages it is drawing when
//! every page decodes at its old size, so sprites draw the new pixels from the next frame, and keeps the old pages
//! otherwise.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, SpriteId, View};
use render::capture::Capturer;
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [64, 64];

fn page(size: u32, rgba: [u8; 4]) -> Vec<u8> {
    RgbaImage {
        width: size,
        height: size,
        pixels: rgba.repeat((size * size) as usize),
    }
    .png_bytes()
    .unwrap()
}

fn sprite() -> SpriteId {
    static SPRITE: std::sync::OnceLock<SpriteId> = std::sync::OnceLock::new();
    *SPRITE.get_or_init(|| {
        let bytes: &'static [u8] = Box::leak(page(8, [255, 0, 0, 255]).into_boxed_slice());
        let atlas: &'static Atlas = Box::leak(Box::new(Atlas {
            pages: Box::leak(vec![bytes].into_boxed_slice()),
            rects: Box::leak(vec![AtlasRect::new(0, 0, 0, 8, 8)].into_boxed_slice()),
            sprites: Box::leak(vec![AtlasSprite::new("swap", 0, 1)].into_boxed_slice()),
        }));
        atlas.sprite("swap").unwrap()
    })
}

fn scene() -> DrawList {
    let mut list = DrawList::default();
    let item = DrawItem::Sprite {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half: Vec2Fx::new(Fx::from_int(4), Fx::from_int(4)),
        sprite: sprite(),
        frame: 0,
        flip_x: false,
        tint: Color::White,
        layer: 0,
    };
    list.push(1, false, item);
    list
}

fn centre(capturer: &mut Capturer) -> [u8; 4] {
    let view = View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: Fx::from_int(8),
    };
    let img = capturer.capture(&scene(), &view, SIZE).unwrap();
    let i = ((32 * img.width + 32) * 4) as usize;
    img.pixels[i..i + 4].try_into().unwrap()
}

#[test]
fn new_pages_of_the_same_size_draw_from_the_next_frame() {
    let mut capturer = Capturer::new().unwrap();
    let before = capturer
        .composer()
        .replace_atlas_pages(vec![page(8, [0, 0, 255, 255])]);
    assert!(
        before.unwrap_err().to_string().contains("no atlas"),
        "nothing to swap before a sprite draws"
    );
    assert_eq!(centre(&mut capturer), [255, 0, 0, 255]);

    let blue = vec![page(8, [0, 0, 255, 255])];
    capturer.composer().replace_atlas_pages(blue).unwrap();
    assert_eq!(centre(&mut capturer), [0, 0, 255, 255]);

    let resized = capturer
        .composer()
        .replace_atlas_pages(vec![page(16, [0, 255, 0, 255])]);
    let message = resized.unwrap_err().to_string();
    assert!(
        message.contains("8x8") && message.contains("16x16"),
        "{message}"
    );
    let extra = capturer
        .composer()
        .replace_atlas_pages(vec![page(8, [0, 255, 0, 255]); 2]);
    assert!(extra.unwrap_err().to_string().contains("1 page"));
    let garbled = capturer
        .composer()
        .replace_atlas_pages(vec![b"no".to_vec()]);
    assert!(garbled.is_err());
    assert_eq!(
        centre(&mut capturer),
        [0, 0, 255, 255],
        "a rejected swap keeps the pages drawing"
    );
}
