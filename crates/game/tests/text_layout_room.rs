//! Laying out text into room kept from the last time gives the same layout and takes no new memory.

use game::Fx;
use game::text::{Align, FontId, LayoutRoom};

const TEXTS: [&str; 6] = [
    "A long first line that wraps a few times, and\na second one\n\nwith a gap",
    "",
    "   spaces   ",
    "Averyveryverylongwordthatmustbreak",
    "\r\n\n",
    "caf\u{e9} \u{4e16}\u{754c}",
];

#[test]
fn room_used_again_gives_the_layout_a_fresh_one_does() {
    let mut room = LayoutRoom::default();
    for text in TEXTS.iter().chain(TEXTS.iter().rev()) {
        for px in [12, 17, 64] {
            for width in [None, Some(Fx::from_int(90)), Some(Fx::ZERO)] {
                for align in [Align::Left, Align::Center, Align::Right] {
                    let font = FontId::DEFAULT;
                    let (fresh, size) = font.scaled_layout(px, text, width, align).unwrap();
                    let used = font.scaled_layout_into(px, text, width, align, &mut room);
                    assert_eq!((used, &room.laid), (Some(size), &fresh), "{text:?} at {px}");
                }
            }
        }
    }
    let none = FontId::DEFAULT.scaled_layout_into(0, "x", None, Align::Left, &mut room);
    assert_eq!(none, None);
}

#[test]
fn a_text_no_longer_than_before_takes_no_memory() {
    let mut room = LayoutRoom::default();
    let mut lay = |text: &str| {
        let width = Some(Fx::from_int(120));
        FontId::DEFAULT.scaled_layout_into(16, text, width, Align::Left, &mut room);
        (room.laid.glyphs.as_ptr(), room.laid.lines.as_ptr())
    };
    let first = lay(TEXTS[0]);
    assert_eq!(lay("Score 1200"), first);
    assert_eq!(lay(TEXTS[0]), first);
}
