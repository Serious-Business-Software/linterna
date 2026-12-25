//! Where the touch controls are, by default and as a player changed them.

use game::platform::TouchMode;
use game::progress::DrawCtx;
use game::touch_controls::{TouchChange, TouchControl, TouchControls, TouchLayout};
use game::{ConfigError, Game, Inputs, Screen, ScreenView, StateHasher, TickCtx};

/// A 1280 by 720 screen with 100 units showing on each side, as on a wide phone.
const WIDE: ScreenView = ScreenView {
    left: -100,
    top: 0,
    right: 1380,
    bottom: 720,
};
const LANDSCAPE: [u16; 2] = [1280, 720];

fn at(mode: TouchMode, layout: &TouchLayout, control: TouchControl) -> Option<[i32; 2]> {
    TouchControls::resolve(mode, LANDSCAPE, WIDE, layout)
        .spot(control)
        .map(|s| s.at)
}

#[test]
fn each_mode_has_its_own_controls_at_the_documented_spots() {
    use TouchControl as C;
    let plain = TouchLayout::default();
    let of = |mode| C::ALL.map(|c| at(mode, &plain, c));
    assert_eq!(
        of(TouchMode::Controls),
        [
            Some([180, 560]),
            Some([1160, 600]),
            None,
            Some([640, 40]),
            None,
            None,
            None
        ]
    );
    assert_eq!(
        of(TouchMode::DualControls),
        [
            Some([-10, 544]),
            Some([1292, 610]),
            Some([1292, 446]),
            None,
            Some([1292, 124]),
            None,
            None
        ],
        "at the edges of what the screen shows"
    );
    assert_eq!(
        of(TouchMode::Pinball),
        [
            None,
            None,
            None,
            None,
            Some([668, 146]),
            Some([646, 1212]),
            Some([324, 1238])
        ]
    );
    assert_eq!(of(TouchMode::Pointer), [None; 7]);
}

#[test]
fn a_moved_control_goes_where_it_is_put_swapped_or_not() {
    for (mode, control) in [
        (TouchMode::Controls, TouchControl::Action),
        (TouchMode::DualControls, TouchControl::Pause),
    ] {
        for swapped in [false, true] {
            let mut layout = TouchLayout::default();
            layout.swapped = swapped;
            layout.move_to(mode, LANDSCAPE, WIDE, control, [300, 400]);
            assert_eq!(at(mode, &layout, control), Some([300, 400]), "{mode:?}");
        }
    }
}

#[test]
fn a_swap_mirrors_every_control_and_a_second_one_undoes_it() {
    let mut layout = TouchLayout::default();
    layout.swapped = true;
    let stick = |l: &TouchLayout| at(TouchMode::Controls, l, TouchControl::Stick);
    assert_eq!(stick(&layout), Some([1100, 560]));
    assert_eq!(
        at(TouchMode::DualControls, &layout, TouchControl::Pause),
        Some([-12, 124]),
        "about the middle of what the screen shows"
    );
    layout.swapped = false;
    assert!(layout.is_default());
}

#[test]
fn a_moved_control_stays_on_a_smaller_screen() {
    let mut layout = TouchLayout::default();
    let (mode, action) = (TouchMode::Controls, TouchControl::Action);
    layout.move_to(mode, LANDSCAPE, WIDE, action, [9000, -9000]);
    assert_eq!(at(mode, &layout, action), Some([1340, 40]));
    let frame = Screen::LANDSCAPE.frame_view();
    let narrow = TouchControls::resolve(mode, LANDSCAPE, frame, &layout);
    assert_eq!(narrow.spot(action).map(|s| s.at), Some([1240, 40]));
}

#[test]
fn a_size_scales_the_touch_area_and_stays_in_bounds() {
    let mut layout = TouchLayout::default();
    let size = |size| TouchChange {
        size,
        ..TouchChange::default()
    };
    layout.set_change(TouchControl::Nudge, size(150));
    let nudge = TouchControls::resolve(TouchMode::Pinball, [720, 1280], WIDE, &layout)
        .spot(TouchControl::Nudge)
        .expect("pinball has a nudge");
    assert_eq!((nudge.half, nudge.size), ([90, 63], 150));
    layout.set_change(TouchControl::Nudge, size(9999));
    assert_eq!(layout.change(TouchControl::Nudge).size, 200);
    layout.set_opacity(0);
    assert_eq!(layout.opacity(), 20);
}

/// A game that draws its own buttons.
struct Arcade;

impl Game for Arcade {
    type Config = ();
    type State = ();
    const NAME: &'static str = "Arcade";
    const TICK_RATE: u32 = 60;
    const TOUCH: TouchMode = TouchMode::DualControls;
    fn init(_: &(), _: u32) -> Result<(), ConfigError> {
        Ok(())
    }
    fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}
    fn hash(_: &(), _: &mut StateHasher) {}
}

#[test]
fn a_game_reads_the_hosts_spots_or_the_default_ones() {
    let pause = |ctx: &DrawCtx| {
        ctx.touch_controls::<Arcade>()
            .spot(TouchControl::Pause)
            .map(|s| s.at)
    };
    assert_eq!(pause(&DrawCtx::plain()), Some([1192, 124]));
    let wide = DrawCtx {
        screen: Some(WIDE),
        ..DrawCtx::plain()
    };
    assert_eq!(pause(&wide), Some([1292, 124]));
    let mut layout = TouchLayout::default();
    let (mode, control) = (TouchMode::DualControls, TouchControl::Pause);
    layout.move_to(mode, LANDSCAPE, WIDE, control, [500, 200]);
    let host = DrawCtx {
        touch: Some(TouchControls::resolve(mode, LANDSCAPE, WIDE, &layout)),
        ..DrawCtx::plain()
    };
    assert_eq!(pause(&host), Some([500, 200]));
}
