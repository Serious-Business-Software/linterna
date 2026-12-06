use fixed::{Fx, WorldPos};
use game::{
    DrawItem, DrawList, Inputs, MouseInput, Space, StateHasher, Ui, UiRect, buttons, mouse_buttons,
};

const BUTTON: UiRect = UiRect::new(px(20), px(20), px(100), px(32));
const SLIDER: UiRect = UiRect::new(px(20), px(60), px(100), px(32));
const ORDER: [u32; 2] = [10, 20];

const fn px(value: i32) -> Fx {
    Fx::from_int(value)
}

fn pointer(x: i32, y: i32, down: bool) -> Inputs {
    Inputs {
        mouse: Some(MouseInput {
            pos: WorldPos::from_units(px(x), px(y)),
            buttons: if down { mouse_buttons::LEFT } else { 0 },
            wheel: 0,
        }),
        ..Inputs::default()
    }
}

fn control(x: i8, y: i8, buttons: u16) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].axis = [x, y];
    inputs.players[0].buttons = buttons;
    inputs
}

fn tick(ui: &mut Ui, input: Inputs, previous: &mut Inputs, value: Fx) -> (bool, Fx) {
    let mut frame = ui.tick(&input, previous, &ORDER);
    let activated = frame.button(10, BUTTON, "Play");
    let value = frame.slider(20, SLIDER, value, px(0), px(10), px(3));
    *previous = input;
    (activated, value)
}

#[test]
fn click_activates_once_on_release_inside() {
    let mut ui = Ui::default();
    let mut previous = Inputs::default();
    let down = pointer(50, 30, true);
    let up = pointer(50, 30, false);
    assert!(!tick(&mut ui, down, &mut previous, px(0)).0);
    assert_eq!(ui.pressed(), Some(10));
    assert!(!tick(&mut ui, down, &mut previous, px(0)).0);
    assert!(tick(&mut ui, up, &mut previous, px(0)).0);
    assert_eq!(ui.pressed(), None);
    assert!(!tick(&mut ui, up, &mut previous, px(0)).0);

    tick(&mut ui, down, &mut previous, px(0));
    assert!(!tick(&mut ui, pointer(130, 30, false), &mut previous, px(0)).0);
    tick(&mut ui, pointer(-1, -1, true), &mut previous, px(0));
    tick(&mut ui, down, &mut previous, px(0));
    assert!(!tick(&mut ui, up, &mut previous, px(0)).0);

    tick(&mut ui, down, &mut previous, px(0));
    tick(&mut ui, pointer(-1, -1, true), &mut previous, px(0));
    assert!(tick(&mut ui, up, &mut previous, px(0)).0);
}

#[test]
fn confirm_activates_the_focused_button_on_a_new_press() {
    let mut ui = Ui::default();
    let mut previous = Inputs::default();
    let confirm = control(0, 0, buttons::START);
    assert!(tick(&mut ui, confirm, &mut previous, px(0)).0);
    assert!(!tick(&mut ui, confirm, &mut previous, px(0)).0);
    tick(&mut ui, control(0, -1, 0), &mut previous, px(0));
    assert!(!tick(&mut ui, confirm, &mut previous, px(0)).0);
    tick(&mut ui, control(0, 1, 0), &mut previous, px(0));
    assert!(tick(&mut ui, confirm, &mut previous, px(0)).0);
}

#[test]
fn focus_moves_in_declaration_order_and_wraps_in_both_directions() {
    let mut ui = Ui::default();
    let mut previous = Inputs::default();
    for (y, expected) in [
        (0, 10),
        (1, 20),
        (1, 20),
        (0, 20),
        (1, 10),
        (-1, 20),
        (0, 20),
        (-1, 10),
    ] {
        tick(&mut ui, control(0, y, 0), &mut previous, px(0));
        assert_eq!(ui.focused(), Some(expected));
    }

    ui.tick(&Inputs::default(), &previous, &[]);
    assert_eq!(ui.focused(), None);
}

#[test]
fn hover_uses_screen_pixels_and_clears_when_mouse_is_missing() {
    let mut ui = Ui::default();
    let mut previous = Inputs::default();
    for (input, expected) in [
        (pointer(20, 20, false), Some(10)),
        (pointer(50, 60, false), Some(20)),
        (pointer(120, 60, false), None),
        (Inputs::default(), None),
    ] {
        tick(&mut ui, input, &mut previous, px(0));
        assert_eq!(ui.hovered(), expected);
        assert_eq!(ui.focused(), Some(10));
    }
}

#[test]
fn slider_steps_clamps_and_drags_from_its_own_press() {
    let mut ui = Ui::default();
    let mut previous = Inputs::default();
    let mut value = px(6);
    for (x, y, expected) in [(1, -1, 9), (1, 0, 9), (0, 0, 9), (1, 0, 10), (-1, 0, 7)] {
        value = tick(&mut ui, control(x, y, 0), &mut previous, value).1;
        assert_eq!(value, px(expected));
    }

    for (input, expected) in [
        (pointer(70, 70, true), 6),
        (pointer(130, 70, true), 10),
        (pointer(10, 70, true), 0),
        (pointer(70, 70, false), 0),
    ] {
        value = tick(&mut ui, input, &mut previous, value).1;
        assert_eq!(value, px(expected));
    }

    let mut ui = Ui::default();
    let current = control(1, 0, 0);
    let previous = Inputs::default();
    let mut frame = ui.tick(&current, &previous, &[20]);
    assert_eq!(
        frame.slider(
            20,
            SLIDER,
            Fx(i32::MAX - 1),
            Fx(i32::MIN),
            Fx(i32::MAX),
            Fx::ONE
        ),
        Fx(i32::MAX)
    );
}

#[test]
fn replay_reproduces_state_and_screen_draws_at_every_tick() {
    let inputs = [
        Inputs::default(),
        pointer(50, 30, true),
        pointer(50, 30, false),
        pointer(65, 70, false),
        control(0, -1, 0),
        control(1, 0, 0),
    ];
    let run = |inputs: &[Inputs]| {
        let mut ui = Ui::default();
        let mut previous = Inputs::default();
        let mut value = px(0);
        let mut snapshots = Vec::new();
        for input in inputs {
            let (activated, next) = tick(&mut ui, *input, &mut previous, value);
            value = next;
            let json = serde_json::to_string(&ui).unwrap();
            assert_eq!(serde_json::from_str::<Ui>(&json).unwrap(), ui);
            let mut hasher = StateHasher::new();
            ui.hash_into(&mut hasher);

            let mut draw_list = DrawList::default();
            let mut draw = ui.draw(&mut draw_list, 100);
            draw.button(10, BUTTON, "Play");
            draw.slider(20, SLIDER, value, px(0), px(10));
            assert_eq!(draw_list.items().len(), 4);
            for (index, (id, snap, _)) in draw_list.items().iter().enumerate() {
                assert_eq!(draw_list.space(index), Space::Screen);
                assert_eq!(*id, 100 + index as u32);
                assert!(*snap);
            }
            assert!(matches!(draw_list.items()[0].2, DrawItem::Rect { .. }));
            assert!(
                matches!(&draw_list.items()[1].2, DrawItem::Text { text, .. } if text == "Play")
            );
            snapshots.push((
                activated,
                value,
                json,
                hasher.finish(),
                draw_list.items().to_vec(),
            ));
        }
        snapshots
    };
    let recording = serde_json::to_string(&inputs).unwrap();
    let replay: Vec<Inputs> = serde_json::from_str(&recording).unwrap();
    let live = run(&inputs);
    assert_eq!(live, run(&replay));
    assert!(live[2].0);
    assert_eq!(live[5].1, px(3));
    assert_ne!(live[0].4, live[1].4);
    assert_ne!(live[2].4, live[3].4);
}

#[test]
fn list_selects_a_row_by_click_or_moves_with_horizontal_input() {
    let mut ui = Ui::default();
    let down = pointer(30, 66, true);
    let up = pointer(30, 66, false);
    let right = control(1, 0, 0);
    let rect = UiRect::new(px(20), px(20), px(100), px(96));
    let items = ["Easy", "Normal", "Hard"];
    let mut selected = 0;
    let mut previous = Inputs::default();
    for (input, expected) in [(down, 0), (up, 1), (right, 2), (right, 2)] {
        let mut frame = ui.tick(&input, &previous, &[30]);
        selected = frame.list(30, rect, &items, selected);
        assert_eq!(selected, expected);
        previous = input;
    }

    let mut draw_list = DrawList::default();
    ui.draw(&mut draw_list, 10).list(30, rect, &items, selected);
    let labels: Vec<_> = draw_list
        .items()
        .iter()
        .filter_map(|(_, _, item)| match item {
            DrawItem::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(labels, items);
}
