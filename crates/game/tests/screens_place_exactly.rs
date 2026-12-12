//! E5 rules 1 and 2: where `Screen::place` puts the frame, what the output shows and the safe area inside it.

use game::platform::SafeArea;
use game::{Placement, Screen, ScreenSetup, ScreenView};

/// The renderer's letterbox before E5, copied so `game` can check against it.
fn letterbox(size: [u32; 2]) -> [u32; 4] {
    let [w, h] = size.map(u64::from);
    let (bw, bh) = if w * 9 <= h * 16 {
        (w, w * 9 / 16)
    } else {
        (h * 16 / 9, h)
    };
    [(w - bw) / 2, (h - bh) / 2, bw, bh].map(|n| n as u32)
}

/// The runner's safe area before E5 (insets top, bottom, left, right), copied likewise.
fn old_safe_area(size: [u32; 2], insets: [u32; 4]) -> SafeArea {
    let [x, y, w, h] = letterbox(size).map(u64::from);
    let [top, bottom, left, right] = insets.map(u64::from);
    let px = |covered: u64, from: u64, box_len: u64, virt: u64| -> u16 {
        let inside = covered.saturating_sub(from).min(box_len);
        u16::try_from((inside * virt).div_ceil(box_len.max(1))).unwrap_or(u16::MAX)
    };
    let (sw, sh) = (u64::from(size[0]), u64::from(size[1]));
    SafeArea {
        top: px(top, y, h, 720),
        bottom: px(bottom, sh.saturating_sub(y + h), h, 720),
        left: px(left, x, w, 1280),
        right: px(right, sw.saturating_sub(x + w), w, 1280),
    }
}

fn view(left: i32, top: i32, right: i32, bottom: i32) -> ScreenView {
    ScreenView {
        left,
        top,
        right,
        bottom,
    }
}

#[test]
fn portrait_sits_on_the_bottom_of_a_phones_safe_area() {
    // An iPhone of 393 by 852 points at 3x with 59 points at the top and 34 at the bottom.
    let p = Screen::PORTRAIT.place([1179, 2556], [0, 177, 0, 102], true);
    assert_eq!(
        p,
        Placement {
            rect: [0, 358, 1179, 2096],
            view: view(0, -219, 720, 1343),
            safe: SafeArea::default(),
        }
    );
    // Not a phone: centred in the same region.
    let p = Screen::PORTRAIT.place([1179, 2556], [0, 177, 0, 102], false);
    assert_eq!(p.rect, [0, 267, 1179, 2096]);
}

#[test]
fn portrait_fits_short_and_narrow_screens() {
    let p = Screen::PORTRAIT.place([750, 1334], [0; 4], true);
    assert_eq!(p.rect, [0, 1, 750, 1333]);
    assert_eq!(p.view, view(0, -1, 720, 1280));
    // 320 by 568 points at 2x: limited by the height.
    let p = Screen::PORTRAIT.place([640, 1136], [0; 4], true);
    assert_eq!(p.rect, [0, 0, 639, 1136]);
    assert_eq!(p.view, view(0, 0, 722, 1280));
}

#[test]
fn portrait_is_centred_in_a_desktop_window() {
    let p = Screen::PORTRAIT.place([1920, 1080], [0; 4], false);
    assert_eq!(p.rect, [656, 0, 607, 1080]);
    assert_eq!(p.view, view(-779, 0, 1500, 1280));
    assert_eq!(p.safe, SafeArea::default());
}

#[test]
fn insets_larger_than_the_drawable_leave_an_empty_frame() {
    let p = Screen::PORTRAIT.place([100, 1000], [0, 600, 0, 600], true);
    assert_eq!(p.rect, [50, 600, 0, 0]);
    assert_eq!(p.view, Screen::PORTRAIT.frame_view());
    let p = Screen::PORTRAIT.place([0, 0], [0; 4], false);
    assert_eq!(p.rect, [0, 0, 0, 0]);
    assert_eq!(p.view, view(0, 0, 720, 1280));
}

#[test]
fn landscape_places_exactly_as_the_old_letterbox() {
    let sizes = [
        1u32, 2, 9, 16, 359, 360, 640, 719, 720, 1179, 1280, 1366, 1920, 2556, 3840,
    ];
    for &w in &sizes {
        for &h in &sizes {
            for phone in [false, true] {
                let p = Screen::LANDSCAPE.place([w, h], [0; 4], phone);
                assert_eq!(p.rect, letterbox([w, h]), "{w}x{h}");
                assert_eq!(p.safe, SafeArea::default(), "{w}x{h}");
            }
            for insets in [
                [0, 59, 0, 34],
                [177, 0, 177, 63],
                [3, 5, 7, 11],
                [5000, 5000, 5000, 5000],
            ] {
                let [l, t, r, b] = insets;
                let p = Screen::LANDSCAPE.place([w, h], insets, true);
                assert_eq!(p.rect, letterbox([w, h]), "{w}x{h} {insets:?}");
                assert_eq!(
                    p.safe,
                    old_safe_area([w, h], [t, b, l, r]),
                    "{w}x{h} {insets:?}"
                );
            }
        }
    }
    let p = Screen::LANDSCAPE.place([2556, 1179], [177, 0, 177, 63], true);
    assert_eq!(p.rect, [230, 0, 2096, 1179]);
    assert_eq!(
        p.safe,
        SafeArea {
            top: 0,
            bottom: 39,
            left: 0,
            right: 0
        }
    );
    assert_eq!(p.view, view(-141, 0, 1421, 720));
}

#[test]
fn setups_place_and_scale_their_insets() {
    let setup = ScreenSetup {
        screen: Screen::PORTRAIT,
        insets: [0, 177, 0, 102],
        phone: true,
    };
    assert_eq!(
        setup.place([1179, 2556]),
        Screen::PORTRAIT.place([1179, 2556], [0, 177, 0, 102], true)
    );
    let half = setup.scaled([1179, 2556], [590, 1278]);
    assert_eq!(half.insets, [0, 89, 0, 51]);
    assert_eq!(half.screen, Screen::PORTRAIT);
    assert!(half.phone);
    assert_eq!(ScreenSetup::default().screen, Screen::LANDSCAPE);
    assert_eq!(ScreenSetup::default().insets, [0; 4]);
    assert!(!ScreenSetup::default().phone);
}
