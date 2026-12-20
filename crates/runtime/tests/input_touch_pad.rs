//! On-screen touch controls (F-141): a floating stick on the left half of the screen, an Action button filling
//! the rest of the right half and a Start button at the top middle. They press player one's default keys
//! (WASD, J and Space), so every game's bindings, replays and recordings see ordinary key presses.

use game::{DrawList, Space};
use runtime::input::{DeviceEvent, KeyCode, TouchPad, TouchPhase};

fn drained(pad: &mut TouchPad) -> Vec<DeviceEvent> {
    let mut out = Vec::new();
    pad.drain(&mut out);
    out
}

fn key(code: KeyCode, down: bool) -> DeviceEvent {
    DeviceEvent::Key(code, down)
}

#[test]
fn the_stick_runs_right_and_lets_go() {
    let mut pad = TouchPad::new([1280, 720]);
    pad.contact(1, TouchPhase::Start, [200., 500.]);
    assert_eq!(drained(&mut pad), vec![], "a touch alone presses nothing");
    pad.contact(1, TouchPhase::Move, [300., 500.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyD, true)]);
    pad.contact(1, TouchPhase::Move, [310., 505.]);
    assert_eq!(drained(&mut pad), vec![], "a held key is not pressed again");
    pad.contact(1, TouchPhase::End, [310., 505.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyD, false)]);
}

#[test]
fn small_stick_moves_press_nothing() {
    let mut pad = TouchPad::new([1280, 720]);
    pad.contact(1, TouchPhase::Start, [200., 500.]);
    pad.contact(1, TouchPhase::Move, [190., 490.]);
    assert_eq!(drained(&mut pad), vec![]);
}

#[test]
fn the_stick_points_left_up_and_down() {
    let mut pad = TouchPad::new([1280, 720]);
    pad.contact(1, TouchPhase::Start, [300., 400.]);
    pad.contact(1, TouchPhase::Move, [200., 400.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyA, true)]);
    pad.contact(1, TouchPhase::Move, [300., 300.]);
    assert_eq!(
        drained(&mut pad),
        vec![key(KeyCode::KeyA, false), key(KeyCode::KeyW, true)]
    );
    pad.contact(1, TouchPhase::Move, [300., 500.]);
    assert_eq!(
        drained(&mut pad),
        vec![key(KeyCode::KeyW, false), key(KeyCode::KeyS, true)]
    );
}

#[test]
fn the_right_half_is_action_and_the_top_middle_is_start() {
    let mut pad = TouchPad::new([1280, 720]);
    pad.contact(2, TouchPhase::Start, [1100., 600.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyJ, true)]);
    pad.contact(2, TouchPhase::End, [1100., 600.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyJ, false)]);
    pad.contact(3, TouchPhase::Start, [600., 30.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::Space, true)]);
    pad.contact(3, TouchPhase::End, [600., 30.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::Space, false)]);
    pad.contact(4, TouchPhase::Start, [1250., 30.]);
    assert_eq!(
        drained(&mut pad),
        vec![key(KeyCode::KeyJ, true)],
        "the top right corner is Action, clear of a score"
    );
}

#[test]
fn run_and_jump_at_once() {
    let mut pad = TouchPad::new([1280, 720]);
    pad.contact(1, TouchPhase::Start, [200., 500.]);
    pad.contact(1, TouchPhase::Move, [300., 500.]);
    pad.contact(2, TouchPhase::Start, [1100., 600.]);
    assert_eq!(
        drained(&mut pad),
        vec![key(KeyCode::KeyD, true), key(KeyCode::KeyJ, true)]
    );
    pad.contact(2, TouchPhase::End, [1100., 600.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyJ, false)]);
}

#[test]
fn a_stick_finger_stays_the_stick_across_the_middle() {
    let mut pad = TouchPad::new([1280, 720]);
    pad.contact(1, TouchPhase::Start, [600., 500.]);
    pad.contact(1, TouchPhase::Move, [760., 500.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyD, true)]);
}

#[test]
fn a_wide_phone_counts_the_side_bars() {
    // An iPhone 17 Pro in landscape is 2622 by 1206 pixels; the 16:9 screen is 2144 wide with 239 pixel bars.
    let mut pad = TouchPad::new([2622, 1206]);
    pad.contact(1, TouchPhase::Start, [100., 900.]);
    pad.contact(1, TouchPhase::Move, [300., 900.]);
    pad.contact(2, TouchPhase::Start, [2600., 1100.]);
    assert_eq!(
        drained(&mut pad),
        vec![key(KeyCode::KeyD, true), key(KeyCode::KeyJ, true)]
    );
}

#[test]
fn cancel_lets_every_key_go() {
    let mut pad = TouchPad::new([1280, 720]);
    pad.contact(1, TouchPhase::Start, [200., 500.]);
    pad.contact(1, TouchPhase::Move, [300., 500.]);
    pad.contact(2, TouchPhase::Start, [1100., 600.]);
    drained(&mut pad);
    pad.contact(1, TouchPhase::Cancel, [300., 500.]);
    pad.contact(2, TouchPhase::Cancel, [1100., 600.]);
    assert_eq!(
        drained(&mut pad),
        vec![key(KeyCode::KeyD, false), key(KeyCode::KeyJ, false)]
    );
    pad.contact(5, TouchPhase::Start, [1100., 600.]);
    pad.release_all();
    assert_eq!(
        drained(&mut pad),
        vec![],
        "released before it was ever drained"
    );
}

#[test]
fn the_controls_draw_on_the_screen_only_while_shown() {
    let mut pad = TouchPad::new([1280, 720]);
    let mut list = DrawList::default();
    pad.draw(&mut list);
    assert_eq!(list.items().len(), 0, "hidden until a touch or `show`");
    pad.contact(1, TouchPhase::Start, [200., 500.]);
    pad.draw(&mut list);
    assert!(list.items().len() >= 3, "a stick, its knob and two buttons");
    assert!((0..list.items().len()).all(|i| list.space(i) == Space::Screen));
    pad.hide();
    let mut hidden = DrawList::default();
    pad.draw(&mut hidden);
    assert_eq!(hidden.items().len(), 0);
    pad.show();
    assert!(pad.is_shown());
}

#[test]
fn dual_controls_supports_stick_action_secondary_pause_and_defers_drawing() {
    let mut pad = TouchPad::dual([1280, 720]);
    pad.show();
    // Dual pads defer drawing to the game's custom HUD
    let mut list = DrawList::default();
    pad.draw(&mut list);
    assert_eq!(list.items().len(), 0);

    // Left stick steers with symmetric 4-way deadzone while right thumb fires & plants charge
    pad.contact(1, TouchPhase::Start, [260., 560.]);
    pad.contact(1, TouchPhase::Move, [260., 530.]); // -30 up triggers KeyW immediately
    pad.contact(2, TouchPhase::Start, [1192., 584.]); // Fire (Action -> KeyJ)
    pad.contact(3, TouchPhase::Start, [1192., 446.]); // Charge (Secondary -> KeyK)
    assert_eq!(
        drained(&mut pad),
        vec![
            key(KeyCode::KeyW, true),
            key(KeyCode::KeyJ, true),
            key(KeyCode::KeyK, true),
        ]
    );
    pad.contact(1, TouchPhase::End, [260., 530.]);
    pad.contact(2, TouchPhase::End, [1192., 584.]);
    pad.contact(3, TouchPhase::End, [1192., 446.]);
    drained(&mut pad);

    // Tapping directly on the D-pad's Right arrow triggers KeyD immediately without dragging
    pad.contact(6, TouchPhase::Start, [135., 544.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyD, true)]);
    pad.contact(6, TouchPhase::End, [135., 544.]);
    drained(&mut pad);

    // Both the upper-right wing Pause button and top-center HUD tap send KeyP
    pad.contact(4, TouchPhase::Start, [1192., 124.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyP, true)]);
    pad.contact(4, TouchPhase::End, [1192., 124.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyP, false)]);

    pad.contact(5, TouchPhase::Start, [640., 30.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyP, true)]);
    pad.contact(5, TouchPhase::End, [640., 30.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyP, false)]);
}

#[test]
fn pinball_touch_pad_supports_multitouch_flippers_launch_nudge_and_pause() {
    let mut pad = TouchPad::pinball([720, 1280]);
    pad.set_screen(game::ScreenSetup {
        screen: game::Screen::PORTRAIT,
        insets: [0; 4],
        phone: true,
    });
    pad.show();

    // Pinball pad defers visual drawing to the game's own HUD.
    let mut list = DrawList::default();
    pad.draw(&mut list);
    assert_eq!(list.items().len(), 0);

    // Right half alone emits ONLY KeyK (Right Flipper), never KeyJ.
    pad.contact(10, TouchPhase::Start, [512., 1238.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyK, true)]);
    pad.contact(10, TouchPhase::End, [512., 1238.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyK, false)]);

    // Right mid-playfield alone emits ONLY KeyK.
    pad.contact(11, TouchPhase::Start, [620., 640.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyK, true)]);
    pad.contact(11, TouchPhase::End, [620., 640.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyK, false)]);

    // Left half alone emits ONLY KeyJ (Left Flipper), never KeyK.
    pad.contact(12, TouchPhase::Start, [108., 1238.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyJ, true)]);
    pad.contact(12, TouchPhase::End, [108., 1238.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyJ, false)]);

    // Simultaneous left & right flipper multi-touch!
    pad.contact(1, TouchPhase::Start, [100., 1140.]); // Left half -> KeyJ (Left Flipper)
    pad.contact(2, TouchPhase::Start, [500., 1140.]); // Right half -> KeyK (Right Flipper)
    assert_eq!(
        drained(&mut pad),
        vec![key(KeyCode::KeyJ, true), key(KeyCode::KeyK, true)]
    );
    pad.contact(1, TouchPhase::End, [100., 1140.]);
    pad.contact(2, TouchPhase::End, [500., 1140.]);
    drained(&mut pad);

    // Bottom-right Launch plunger hold -> ONLY Space
    pad.contact(3, TouchPhase::Start, [646., 1212.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::Space, true)]);
    pad.contact(3, TouchPhase::End, [646., 1212.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::Space, false)]);

    // Bottom-center Nudge -> ONLY KeyW
    pad.contact(4, TouchPhase::Start, [324., 1238.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyW, true)]);
    pad.contact(4, TouchPhase::End, [324., 1238.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyW, false)]);

    // Top-right Pause [II] -> ONLY KeyP
    pad.contact(5, TouchPhase::Start, [668., 146.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyP, true)]);
    pad.contact(5, TouchPhase::End, [668., 146.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyP, false)]);

    // Spot just above NUDGE still routes cleanly to flipper, not NUDGE.
    pad.contact(6, TouchPhase::Start, [324., 1152.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyJ, true)]);
    pad.contact(6, TouchPhase::End, [324., 1152.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyJ, false)]);
}

#[test]
fn dual_controls_align_with_ultrawide_iphone_bleed_wings() {
    // iPhone 16 Pro landscape (2622x1206) with bleed enabled and true landscape safe area.
    let viewport = [2622, 1206];
    let setup = game::ScreenSetup {
        screen: game::Screen::LANDSCAPE.bleed(true),
        insets: [186, 0, 186, 63],
        phone: true,
    };
    let placed = setup.place(viewport);
    let view = placed.view;
    let to_px = |sx: f32, sy: f32| -> [f32; 2] {
        let [bx, by, bw, bh] = placed.rect.map(|v| v as f32);
        let [sw, sh] = setup.screen.size.map(|v| v as f32);
        [bx + sx * bw / sw, by + sy * bh / sh]
    };

    let mut pad = TouchPad::dual(viewport);
    pad.set_screen(setup);
    pad.show();

    // Right wing Pause button (view.right - 88, 124) -> KeyP
    let pause_px = to_px(view.right as f32 - 88., 124.);
    pad.contact(10, TouchPhase::Start, pause_px);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyP, true)]);
    pad.contact(10, TouchPhase::End, pause_px);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyP, false)]);

    // Right wing Charge button (view.right - 88, 446) -> KeyK
    let charge_px = to_px(view.right as f32 - 88., 446.);
    pad.contact(11, TouchPhase::Start, charge_px);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyK, true)]);
    pad.contact(11, TouchPhase::End, charge_px);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyK, false)]);

    // Right wing Fire button (view.right - 88, 584) -> KeyJ
    let fire_px = to_px(view.right as f32 - 88., 584.);
    pad.contact(12, TouchPhase::Start, fire_px);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyJ, true)]);
    pad.contact(12, TouchPhase::End, fire_px);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyJ, false)]);

    // Left wing D-pad direct arm taps (view.left + 90, 544) -> WASD
    let dpad_cx = view.left as f32 + 90.;
    let dpad_cy = 544.;
    for (id, dx, dy, expected) in [
        (20, -44., 0., KeyCode::KeyA),
        (21, 44., 0., KeyCode::KeyD),
        (22, 0., -44., KeyCode::KeyW),
        (23, 0., 44., KeyCode::KeyS),
    ] {
        let p = to_px(dpad_cx + dx, dpad_cy + dy);
        pad.contact(id, TouchPhase::Start, p);
        assert_eq!(drained(&mut pad), vec![key(expected, true)]);
        pad.contact(id, TouchPhase::End, p);
        assert_eq!(drained(&mut pad), vec![key(expected, false)]);
    }
}

#[test]
fn dual_controls_snaps_to_single_cardinal_axis_with_hysteresis() {
    let mut pad = TouchPad::dual([1280, 720]);
    pad.show();

    // Tap Right arm of D-pad (90 + 50, 544) -> KeyD only
    pad.contact(1, TouchPhase::Start, [140., 544.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyD, true)]);

    // Thumb drifts down past the diagonal (+60px down against +50px right) but within the 1.3 hysteresis margin, so a
    // plain `ax >= ay` comparison would swap to down here and the hysteresis must hold KeyD.
    pad.contact(1, TouchPhase::Move, [140., 604.]);
    assert_eq!(drained(&mut pad), vec![]);

    // Thumb intentionally slides clearly downward (+75px down vs +25px right): cleanly swaps to KeyS!
    pad.contact(1, TouchPhase::Move, [115., 619.]);
    assert_eq!(
        drained(&mut pad),
        vec![key(KeyCode::KeyD, false), key(KeyCode::KeyS, true)]
    );

    pad.contact(1, TouchPhase::End, [115., 619.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyS, false)]);
}

fn portrait_pinball_pad() -> TouchPad {
    let mut pad = TouchPad::pinball([720, 1280]);
    pad.set_screen(game::ScreenSetup {
        screen: game::Screen::PORTRAIT,
        insets: [0; 4],
        phone: true,
    });
    pad.show();
    pad
}

#[test]
fn a_pinball_finger_takes_the_role_of_the_zone_it_slides_into() {
    let mut pad = portrait_pinball_pad();

    // A thumb that lands on the left flipper and slides to the right half swaps flippers.
    pad.contact(1, TouchPhase::Start, [200., 900.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyJ, true)]);
    pad.contact(1, TouchPhase::Move, [500., 900.]);
    assert_eq!(
        drained(&mut pad),
        vec![key(KeyCode::KeyJ, false), key(KeyCode::KeyK, true)]
    );

    // Sliding onto the Launch zone holds Space, and sliding off it lets go.
    pad.contact(1, TouchPhase::Move, [646., 1212.]);
    assert_eq!(
        drained(&mut pad),
        vec![key(KeyCode::Space, true), key(KeyCode::KeyK, false)]
    );
    pad.contact(1, TouchPhase::Move, [300., 600.]);
    assert_eq!(
        drained(&mut pad),
        vec![key(KeyCode::KeyJ, true), key(KeyCode::Space, false)]
    );
    pad.contact(1, TouchPhase::End, [300., 600.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyJ, false)]);
}

#[test]
fn pinball_cancel_and_release_all_let_go_of_every_key() {
    let mut pad = portrait_pinball_pad();
    pad.contact(1, TouchPhase::Start, [200., 900.]);
    pad.contact(2, TouchPhase::Start, [500., 900.]);
    assert_eq!(drained(&mut pad).len(), 2);

    pad.contact(1, TouchPhase::Cancel, [200., 900.]);
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyJ, false)]);

    pad.release_all();
    assert_eq!(drained(&mut pad), vec![key(KeyCode::KeyK, false)]);

    // A move or end for a finger the pad never saw is ignored.
    pad.contact(9, TouchPhase::Move, [100., 100.]);
    pad.contact(9, TouchPhase::End, [100., 100.]);
    assert_eq!(drained(&mut pad), vec![]);
}
