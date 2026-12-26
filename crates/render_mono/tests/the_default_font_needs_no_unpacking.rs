//! The engine's own letters are drawn from bits in the program, the same as from its PNG and with no working memory.

mod atlas;

use atlas::{at, draw};
use game::one_bit::OneBit;
use game::text::{Align, DEFAULT_FONT_ATLAS, DEFAULT_FONT_JSON, FontAsset, FontId};
use game::{Color, DrawItem, DrawList};
use render_mono::Renderer;

static FROM_PNG: FontAsset = FontAsset::new(DEFAULT_FONT_JSON, DEFAULT_FONT_ATLAS);

#[test]
fn every_letter_is_the_same_at_every_size() {
    let mut renderers = [0; 2].map(|_| Renderer::new([400, 240], OneBit::THRESHOLD));
    let letters: String = (0x21u8..=0x7e).chain(0xa1..=0xff).map(char::from).collect();
    for px in [12, 16, 20, 24, 32, 40, 48, 64, 18, 90] {
        for (at_letter, letter) in letters.char_indices() {
            let fonts = [FontId::DEFAULT, FontId::new(&FROM_PNG)];
            for (renderer, font) in renderers.iter_mut().zip(fonts) {
                let mut list = DrawList::default();
                let text = DrawItem::Text {
                    pos: at(-20, 14),
                    text: format!("{letter}{letter}"),
                    font,
                    px,
                    color: Color::Black,
                    align: Align::Left,
                    max_width: None,
                    layer: 0,
                };
                list.push(1, false, text);
                draw(renderer, &list);
            }
            let same = renderers[0].frame() == renderers[1].frame();
            assert!(same, "{letter} ({at_letter}) at {px}");
        }
    }
    let memory = renderers.each_ref().map(|r| r.report().memory);
    assert_eq!(memory[0], 0);
    assert!(memory[1] > 0);
}
