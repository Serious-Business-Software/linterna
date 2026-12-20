//! CL contract test 1: `Color::Rgba` and the colour helpers. `rgba`, `palette_index`, `srgb` and `with_alpha` agree
//! with the palette for every named colour and pass a custom colour through; `From` works both ways and keeps a
//! custom alpha.

use game::draw::PALETTE_SRGB;
use game::{Color, Rgba};

const NAMED: [Color; 13] = [
    Color::Clear,
    Color::White,
    Color::Gray,
    Color::Red,
    Color::Orange,
    Color::Yellow,
    Color::Green,
    Color::Cyan,
    Color::Blue,
    Color::Purple,
    Color::Pink,
    Color::Black,
    Color::Dim,
];

#[test]
fn named_colours_keep_their_palette_entries() {
    for (n, color) in NAMED.into_iter().enumerate() {
        assert_eq!(color.palette_index(), Some(n as u8), "{color:?}");
        assert_eq!(color.srgb(), PALETTE_SRGB[n], "{color:?}");
        let [r, g, b] = PALETTE_SRGB[n];
        let alpha = if n == 0 { 0 } else { 255 };
        assert_eq!(color.rgba(), Rgba::new(r, g, b, alpha), "{color:?}");
        assert_eq!(Rgba::from(color), color.rgba(), "{color:?}");
        let half = if n == 0 { 0 } else { 128 };
        assert_eq!(color.with_alpha(128), Rgba::new(r, g, b, half), "{color:?}");
    }
}

#[test]
fn a_custom_colour_passes_through() {
    let c = Rgba::new(58, 127, 32, 200);
    let color = Color::Rgba(c);
    assert_eq!(color.palette_index(), None);
    assert_eq!(color.rgba(), c);
    assert_eq!(color.srgb(), [58, 127, 32]);
    assert_eq!(color.with_alpha(40), Rgba::new(58, 127, 32, 40));
    assert_eq!(Color::from(c), color);
    assert_eq!(
        Rgba::from(color),
        c,
        "a custom alpha survives the conversion"
    );
}

#[test]
fn a_custom_colour_equal_to_a_palette_entry_is_still_its_own_value() {
    let white = Color::Rgba(Rgba::rgb(255, 255, 255));
    assert_ne!(white, Color::White);
    assert_eq!(white.rgba(), Color::White.rgba());
}

#[test]
fn colours_can_be_constants() {
    const EMBER: Color = Color::Rgba(Rgba::rgb(240, 120, 40));
    const EMBER_SRGB: [u8; 3] = EMBER.srgb();
    const CLEAR: Rgba = Color::Clear.rgba();
    assert_eq!(EMBER_SRGB, [240, 120, 40]);
    assert_eq!(CLEAR, Rgba::new(0, 0, 0, 0));
}
