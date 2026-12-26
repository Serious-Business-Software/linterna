//! Resize and fold contract: the window a game draws in, its safe part and its fold, in the game's virtual pixels.

use game::progress::DrawCtx;
use game::{Fold, Screen, ScreenSetup, ScreenView, WindowView};

fn view(left: i32, top: i32, right: i32, bottom: i32) -> ScreenView {
    ScreenView {
        left,
        top,
        right,
        bottom,
    }
}

fn on(screen: Screen, insets: [u32; 4]) -> ScreenSetup {
    ScreenSetup {
        screen,
        insets,
        phone: true,
    }
}

/// The Duo's displays at 3x: closed and upright, open and upright, open on its side.
const CLOSED: [u32; 2] = [1398, 2034];
const OPEN_UPRIGHT: [u32; 2] = [2007, 2853];
const OPEN_WIDE: [u32; 2] = [2853, 2007];

#[test]
fn a_landscape_game_sees_its_bars_and_the_safe_part_of_them() {
    let w = on(Screen::LANDSCAPE, [0, 246, 0, 102]).window(OPEN_UPRIGHT, None);
    assert!(w.shown.is_upright());
    assert_eq!((w.shown.left, w.shown.right), (0, 1280));
    // The frame is 2007 by 1128 px, so 2853 px of height is 1821 virtual pixels, and the view rounds outward.
    assert_eq!(w.shown.bottom - w.shown.top, 1822);
    assert_eq!(w.safe, view(0, -393, 1280, 1205));
    assert_eq!(w.fold, None);
}

#[test]
fn a_fold_is_a_strip_across_the_window_open_or_bent() {
    // 455.5 to 495.5 points at 3x: 1366.5 rounds to 1366 and 1487 pixels.
    let setup = on(Screen::LANDSCAPE, [0, 0, 252, 0]);
    let book = setup.window(OPEN_WIDE, Some(([1366, 0, 1487, 2007], true)));
    let fold = book.fold.unwrap();
    assert!(fold.bent && fold.is_upright() && !book.shown.is_upright());
    assert!(book.shown.left < fold.area.left && fold.area.right < book.shown.right);
    assert!(fold.area.top <= book.shown.top && fold.area.bottom >= book.shown.bottom);
    // Never narrower than on the glass, and the same strip while flat.
    let px =
        i64::from(fold.area.right - fold.area.left) * i64::from(setup.place(OPEN_WIDE).rect[2]);
    assert!(px >= 121 * 1280);
    let flat = setup.window(OPEN_WIDE, Some(([1366, 0, 1487, 2007], false)));
    assert_eq!(
        flat.fold,
        Some(Fold {
            bent: false,
            ..fold
        })
    );

    let laptop = on(Screen::PORTRAIT, [0, 246, 0, 102])
        .window(OPEN_UPRIGHT, Some(([0, 1366, 2007, 1487], true)));
    assert!(!laptop.fold.unwrap().is_upright());
}

#[test]
fn a_strip_from_before_a_turn_or_a_close_is_no_fold() {
    let wide = Some(([1366, 0, 1487, 2007], true));
    let setup = on(Screen::LANDSCAPE, [0; 4]);
    // The strip of the open phone on its side, after a turn, after closing, and in half of the screen.
    assert_eq!(setup.window(OPEN_UPRIGHT, wide).fold, None);
    assert_eq!(setup.window(CLOSED, wide).fold, None);
    assert_eq!(setup.window([1366, 2007], wide).fold, None);
    // Along an edge, off the window, turned inside out, and empty.
    for strip in [
        [0, 0, 60, 2007],
        [-200, 0, -80, 2007],
        [1487, 0, 1366, 2007],
        [1366, 0, 1366, 2007],
        [1366, 400, 1487, 1200],
        [0, 0, 0, 0],
        [i32::MIN, i32::MIN, i32::MAX, i32::MAX],
    ] {
        assert_eq!(
            setup.window(OPEN_WIDE, Some((strip, true))).fold,
            None,
            "{strip:?}"
        );
    }
}

#[test]
fn every_shape_has_a_window_and_the_safe_part_is_never_too_large() {
    let sizes = [
        [1, 1],
        [40, 3000],
        [3000, 40],
        [1000, 1000],
        CLOSED,
        OPEN_WIDE,
    ];
    for screen in [Screen::LANDSCAPE, Screen::PORTRAIT] {
        for size in sizes {
            for insets in [[0; 4], [7, 11, 13, 17], [9000; 4], [u32::MAX; 4]] {
                let setup = on(screen, insets);
                let (w, placed) = (setup.window(size, None), setup.place(size));
                assert!(w.safe.left <= w.safe.right && w.safe.top <= w.safe.bottom);
                let [x, y, fw, fh] = placed.rect.map(i64::from);
                if fw == 0 || fh == 0 {
                    assert_eq!(
                        (w.shown, w.safe),
                        (screen.frame_view(), screen.frame_view())
                    );
                    continue;
                }
                // Back in pixels, the safe part covers none of the insets.
                let [vw, vh] = screen.size.map(i64::from);
                if insets.iter().all(|&i| 0 < i && i < 20) && size.iter().all(|&s| s > 40) {
                    let [l, t, r, b] = insets.map(i64::from);
                    assert!(x * vw + i64::from(w.safe.left) * fw >= l * vw);
                    assert!(y * vh + i64::from(w.safe.top) * fh >= t * vh);
                    assert!(x * vw + i64::from(w.safe.right) * fw <= (i64::from(size[0]) - r) * vw);
                    assert!(
                        y * vh + i64::from(w.safe.bottom) * fh <= (i64::from(size[1]) - b) * vh
                    );
                }
            }
        }
    }
}

struct Upright;

impl game::Game for Upright {
    type Config = ();
    type State = ();
    const NAME: &'static str = "upright";
    const TICK_RATE: u32 = 60;
    const SCREEN: Screen = Screen::PORTRAIT;
    fn init(_: &(), _: u32) -> Result<(), game::ConfigError> {
        Ok(())
    }
    fn tick(_: &mut (), _: &game::Inputs, _: &mut game::TickCtx) {}
    fn hash(_: &(), _: &mut game::StateHasher) {}
    fn draw(_: &(), _: &mut game::DrawList) {}
}

#[test]
fn a_game_drawn_with_no_window_sees_its_frame() {
    let frame = Screen::PORTRAIT.frame_view();
    let whole = |shown| WindowView {
        shown,
        safe: shown,
        fold: None,
    };
    assert_eq!(DrawCtx::plain().window_view::<Upright>(), whole(frame));
    let shown = view(0, -100, 720, 1380);
    let ctx = DrawCtx {
        screen: Some(shown),
        ..DrawCtx::plain()
    };
    assert_eq!(ctx.window_view::<Upright>(), whole(shown));
    let window = on(Screen::PORTRAIT, [0, 246, 0, 102]).window(CLOSED, None);
    let ctx = DrawCtx {
        window: Some(window),
        ..DrawCtx::plain()
    };
    assert_eq!(ctx.window_view::<Upright>(), window);
}
