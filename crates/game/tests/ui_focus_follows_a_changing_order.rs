//! Focus and presses while the list of widgets changes, against a plain model.

use fixed::{Fx, WorldPos, rand};
use game::{Inputs, MouseInput, Ui, UiRect, mouse_buttons};

/// Each widget has a row of its own.
fn row(id: u32) -> UiRect {
    let [top, height] = [8 * id as i32, 8].map(Fx::from_int);
    UiRect::new(Fx::ZERO, top, Fx::from_int(50), height)
}

fn inputs(up: i8, on: Option<u32>, down: bool) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].axis[1] = up;
    inputs.mouse = on.map(|id| MouseInput {
        pos: WorldPos::from_units(Fx::from_int(9), Fx::from_int(8 * id as i32 + 4)),
        buttons: if down { mouse_buttons::LEFT } else { 0 },
        wheel: 0,
    });
    inputs
}

#[test]
fn focus_and_presses_follow_a_changing_order() {
    let mut ui = Ui::default();
    let (mut focused, mut pressed) = (None::<u32>, None::<u32>);
    let (mut up, mut down, mut previous) = (0, false, Inputs::default());
    let mut order = Vec::new();
    let (mut clicks, mut gone) = (0, 0);
    for tick in 0..40_000 {
        let r = |n: u32, of: u32| rand(1, tick, n, 0) % of;
        if r(0, 6) == 0 {
            // Sometimes empty, and sometimes with a widget twice
            order = (0..r(1, 9)).map(|n| r(10 + n, 12)).collect();
        }
        let before = (up, down);
        if r(2, 3) == 0 {
            up = r(3, 3) as i8 - 1;
        }
        if r(4, 3) == 0 {
            down = !down;
        }
        let on = r(5, 12);
        let input = inputs(up, Some(on), down);

        let place = focused.and_then(|id| order.iter().position(|&other| other == id));
        gone += u32::from(focused.is_some() && place.is_none());
        let (place, len) = (place.unwrap_or(0), order.len());
        focused = (len > 0).then(|| {
            order[match up {
                1 if before.0 != 1 => (place + len - 1) % len,
                -1 if before.0 != -1 => (place + 1) % len,
                _ => place,
            }]
        });
        pressed = pressed.filter(|id| order.contains(id));
        let released = if down { None } else { pressed.take() };
        let shown = order.contains(&on);
        if shown && down && !before.1 {
            (focused, pressed) = (Some(on), Some(on));
        }

        let mut frame = ui.tick(&input, &previous, &order);
        let mut clicked = Vec::new();
        for &id in &order {
            if frame.button(id, row(id), "") && !clicked.contains(&id) {
                clicked.push(id);
            }
        }
        let want = released.filter(|&id| id == on && shown);
        assert_eq!(clicked, Vec::from_iter(want), "tick {tick}");
        assert_eq!((ui.focused(), ui.pressed()), (focused, pressed), "{tick}");
        clicks += clicked.len();
        previous = input;
    }
    assert!(clicks > 100 && gone > 1000, "{clicks} {gone}");
}
