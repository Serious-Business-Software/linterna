//! A font draws text at any size from its nearest packed size, and measuring at any size matches what is drawn:
//! a packed size measures exactly as `measure`, another scales the nearest packed size's measure.

use fixed::Fx;
use game::text::{Align, FontId, default_font};

#[test]
fn the_nearest_packed_size_is_picked_with_ties_going_up() {
    let font = default_font();
    let picks: Vec<(u16, Option<u16>)> = [0, 1, 12, 13, 14, 16, 18, 22, 28, 36, 44, 56, 64, 200]
        .into_iter()
        .map(|px| (px, font.nearest_size(px)))
        .collect();
    assert_eq!(
        picks,
        [
            (0, None),
            (1, Some(12)),
            (12, Some(12)),
            (13, Some(12)),
            (14, Some(16)),
            (16, Some(16)),
            (18, Some(20)),
            (22, Some(24)),
            (28, Some(32)),
            (36, Some(40)),
            (44, Some(48)),
            (56, Some(64)),
            (64, Some(64)),
            (200, Some(64)),
        ]
    );
}

#[test]
fn measuring_at_any_size_matches_the_drawn_size() {
    let text = "Daily Tide";
    for px in [12, 16, 24, 48, 64] {
        assert_eq!(
            FontId::DEFAULT.measure_scaled(px, text),
            FontId::DEFAULT.measure(px, text),
            "{px} px is packed"
        );
        let (laid, size) = FontId::DEFAULT
            .scaled_layout(px, text, None, Align::Left)
            .unwrap();
        assert_eq!(size, px);
        assert_eq!(
            Some(laid),
            FontId::DEFAULT.layout(px, text, None, Align::Left)
        );
    }
    let [w16, h16] = FontId::DEFAULT.measure(16, text).unwrap();
    let [w14, h14] = FontId::DEFAULT.measure_scaled(14, text).unwrap();
    assert_eq!(w14, Fx(w16.0 * 14 / 16));
    assert_eq!(h14, Fx(h16.0 * 14 / 16));
    assert_eq!(FontId::DEFAULT.measure(14, text), None);
    assert_eq!(FontId::DEFAULT.measure_scaled(0, text), None);
}

#[test]
fn a_wrap_width_at_an_unpacked_size_wraps_as_drawn() {
    let text = "the tide comes in";
    let (laid, size) = FontId::DEFAULT
        .scaled_layout(14, text, Some(Fx::from_int(70)), Align::Left)
        .unwrap();
    assert_eq!(size, 16);
    let at_16 = FontId::DEFAULT
        .layout(
            16,
            text,
            Some(Fx(Fx::from_int(70).0 * 16 / 14)),
            Align::Left,
        )
        .unwrap();
    assert_eq!(laid, at_16);
    assert!(laid.lines.len() > 1);
}
