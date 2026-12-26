//! `ScreenFit::Whole`: a frame of pixel art is enlarged only by a whole number of times.

use game::{Screen, ScreenFit};

const PIXELS: Screen = Screen {
    size: [400, 240],
    fit: ScreenFit::Whole,
    ..Screen::LANDSCAPE
};

fn rect(size: [u32; 2]) -> [u32; 4] {
    PIXELS.place(size, [0; 4], false).rect
}

#[test]
fn the_frame_is_a_whole_number_of_times_its_size() {
    assert_eq!(rect([400, 240]), [0, 0, 400, 240]);
    assert_eq!(rect([799, 480]), [199, 120, 400, 240]);
    assert_eq!(rect([800, 480]), [0, 0, 800, 480]);
    assert_eq!(rect([1512, 982]), [156, 131, 1200, 720]);
    for (w, h) in (0..60).flat_map(|h| (0..60).map(move |w| (400 + w * 37, 240 + h * 41))) {
        let [x, y, bw, bh] = rect([w, h]);
        assert_eq!((bw % 400, bh % 240, bw / 400), (0, 0, bh / 240));
        assert!(x + bw <= w && y + bh <= h, "{w} by {h}");
        assert!(bw + 400 > w || bh + 240 > h, "{w} by {h} has room for more");
    }
}

#[test]
fn a_small_drawable_shows_the_whole_frame_as_usual() {
    let usual = Screen {
        fit: ScreenFit::Output,
        ..PIXELS
    };
    for size in [[399, 900], [200, 200], [300, 60], [1, 1], [0, 0], [0, 50]] {
        assert_eq!(
            PIXELS.place(size, [0; 4], false),
            usual.place(size, [0; 4], false)
        );
    }
}

#[test]
fn the_view_and_the_safe_area_follow_the_bars() {
    let placed = PIXELS.place([1000, 600], [150, 0, 0, 0], true);
    assert_eq!(placed.rect, [100, 60, 800, 480]);
    let view = placed.view;
    assert_eq!(
        [view.left, view.top, view.right, view.bottom],
        [-50, -30, 450, 270]
    );
    // 150 pixels are covered, 50 of them of the frame, which are 25 of its own.
    assert_eq!((placed.safe.left, placed.safe.right), (25, 0));
}
