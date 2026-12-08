//! Conformance test 20 of the UI toolkit contract: Fixed rule 15's ratios for every text, ring and edge pair of
//! the default theme in both contrasts, computed here by the WCAG 2 formula independently of the theme's check.

use game::Rgba;
use game::widget::Role;
use ui::{Contrast, Theme, WidgetState};

fn luminance(c: Rgba) -> f64 {
    let channel = |v: u8| {
        let s = f64::from(v) / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b)
}

fn ratio(a: Rgba, b: Rgba) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn over(top: Rgba, under: Rgba) -> Rgba {
    let a = u32::from(top.a);
    let mix = |t: u8, u: u8| ((u32::from(t) * a + u32::from(u) * (255 - a) + 127) / 255) as u8;
    Rgba::new(
        mix(top.r, under.r),
        mix(top.g, under.g),
        mix(top.b, under.b),
        255,
    )
}

const ROLES: [Role; 11] = [
    Role::Label,
    Role::Rich,
    Role::Button,
    Role::Toggle,
    Role::Slider,
    Role::Progress,
    Role::Tabs,
    Role::Slot,
    Role::TextField,
    Role::Column,
    Role::Modal,
];

#[test]
fn every_default_pair_meets_its_ratio() {
    let theme = Theme::default();
    let mut checked = 0;
    for contrast in [Contrast::Normal, Contrast::High] {
        let bg = theme.color("background", contrast).unwrap();
        let ring = theme.focus_color(contrast);
        assert!(
            ratio(ring, bg) >= 3.0,
            "{contrast:?} ring {}",
            ratio(ring, bg)
        );
        for role in ROLES {
            for class in [
                None,
                Some("panel"),
                Some("dialog"),
                Some("danger"),
                Some("menu"),
            ] {
                for state in WidgetState::ALL {
                    let s = theme.style(role, class, state, contrast);
                    let fill = s.fill.map_or(bg, |f| over(f, bg));
                    let r = ratio(s.text, fill);
                    assert!(
                        r >= 4.5,
                        "{contrast:?} {role:?} {class:?} {state:?} text {r:.2}"
                    );
                    if let (Some(edge), true) = (s.border, s.border_width > 0) {
                        let r = ratio(edge, bg);
                        assert!(
                            r >= 3.0,
                            "{contrast:?} {role:?} {class:?} {state:?} edge {r:.2}"
                        );
                    }
                    checked += 1;
                }
            }
        }
        let tip = theme.style_for("tooltip", None, WidgetState::Normal, contrast);
        assert!(ratio(tip.text, tip.fill.map_or(bg, |f| over(f, bg))) >= 4.5);
    }
    assert_eq!(checked, 2 * 11 * 5 * 7);
}

#[test]
fn the_themes_own_ratio_agrees_with_the_formula() {
    let white = Rgba::new(255, 255, 255, 255);
    let black = Rgba::new(0, 0, 0, 255);
    assert!((ui::ratio(white, black) - 21.0).abs() < 1e-9);
    assert!((ui::ratio(white, white) - 1.0).abs() < 1e-9);
    let grey = Rgba::new(0x77, 0x77, 0x77, 255);
    assert!((ui::ratio(grey, white) - ratio(grey, white)).abs() < 1e-12);
    assert_eq!((ui::TEXT_RATIO, ui::EDGE_RATIO), (4.5, 3.0));
}
