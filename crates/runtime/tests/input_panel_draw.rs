//! The controls panel draws its rows and buttons in screen space through the game UI.

use game::{Color, DrawItem, DrawList, Inputs, Space, Ui, buttons};
use runtime::input::{
    ActionManifest, ActionMap, AimSource, AxisSlot, AxisSource, Binding, ControlsPanel,
    DigitalSource, KeyCode, MouseButton, PadAxis, PlayerBindings, RecordedControl, SignedAxis,
    source_label,
};

fn manifest() -> ActionManifest {
    let mut defaults = PlayerBindings::new();
    defaults.insert(
        "action".into(),
        Binding::Button(vec![
            DigitalSource::Key(KeyCode::KeyJ),
            DigitalSource::Mouse(MouseButton::Left),
        ]),
    );
    defaults.insert("aim".into(), Binding::Aim(vec![]));
    defaults.insert(
        "move_x".into(),
        Binding::Axis {
            negative: vec![DigitalSource::Key(KeyCode::KeyA)],
            positive: vec![DigitalSource::Key(KeyCode::KeyD)],
            analog: vec![SignedAxis {
                source: AxisSource::Pad(PadAxis::LeftX),
                inverted: false,
            }],
        },
    );
    ActionManifest {
        targets: [
            ("action", RecordedControl::Button(0)),
            ("aim", RecordedControl::Aim),
            ("move_x", RecordedControl::Axis(AxisSlot::X)),
        ]
        .into_iter()
        .map(|(name, target)| (name.to_owned(), target))
        .collect(),
        defaults: std::array::from_fn(|_| defaults.clone()),
        stick_deadzone: 0.25,
    }
}

fn map() -> ActionMap {
    ActionMap::from_profile(&manifest(), &Default::default()).unwrap()
}

fn labels(list: &DrawList) -> Vec<String> {
    list.items()
        .iter()
        .filter_map(|(_, _, item)| match item {
            DrawItem::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn colors(list: &DrawList) -> Vec<Color> {
    list.items()
        .iter()
        .filter_map(|(_, _, item)| match item {
            DrawItem::Rect { color, .. } => Some(*color),
            _ => None,
        })
        .collect()
}

fn control(buttons: u16) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].buttons = buttons;
    inputs
}

#[test]
fn rows_show_each_actions_effective_binding() {
    let panel = ControlsPanel::new();
    let mut list = DrawList::default();
    panel.draw(&Ui::default(), &mut list, 100, &manifest(), &map());
    assert_eq!(
        labels(&list),
        [
            "action: KeyJ or Mouse Left",
            "aim: unbound",
            "move_x: -KeyA +KeyD +Pad LeftX",
            "P1",
            "Reset",
            "Back",
        ]
    );
    let colors = colors(&list);
    assert_eq!(colors.len(), 6);
    assert!(colors.iter().all(|color| *color == Color::Dim));
    for index in 0..list.items().len() {
        assert_eq!(list.space(index), Space::Screen);
    }
}

#[test]
fn the_focused_row_and_a_capturing_row_are_marked() {
    let manifest = manifest();
    let map = map();
    let mut panel = ControlsPanel::new();
    let mut board = Ui::default();
    let mut previous = Inputs::default();
    let start = control(buttons::START);
    panel.tick(&mut board, &start, &previous, &manifest, &[]);
    previous = start;
    panel.tick(&mut board, &Inputs::default(), &previous, &manifest, &[]);
    assert!(panel.capturing());
    let mut list = DrawList::default();
    panel.draw(&board, &mut list, 100, &manifest, &map);
    assert_eq!(
        labels(&list),
        [
            "action: press an input",
            "aim: unbound",
            "move_x: -KeyA +KeyD +Pad LeftX",
            "P1",
            "Reset",
            "Back",
        ]
    );
    assert_eq!(
        colors(&list),
        [
            Color::Blue,
            Color::Dim,
            Color::Dim,
            Color::Dim,
            Color::Dim,
            Color::Dim
        ]
    );
}

#[test]
fn binding_and_source_labels_name_physical_tokens() {
    assert_eq!(
        source_label(&DigitalSource::Pad(runtime::input::PadButton::South)),
        "Pad South"
    );
    assert_eq!(source_label(&DigitalSource::Tap), "Tap");
    let mut overrides: [PlayerBindings; 4] = Default::default();
    overrides[1].insert(
        "aim".into(),
        Binding::Aim(vec![AimSource::Pad([PadAxis::RightX, PadAxis::RightY])]),
    );
    overrides[1].insert(
        "move_x".into(),
        Binding::Axis {
            negative: vec![DigitalSource::Key(KeyCode::KeyA)],
            positive: vec![],
            analog: vec![
                SignedAxis {
                    source: AxisSource::DragX,
                    inverted: false,
                },
                SignedAxis {
                    source: AxisSource::Pinch,
                    inverted: true,
                },
            ],
        },
    );
    let map = ActionMap::from_profile(&manifest(), &overrides).unwrap();
    let mut panel = ControlsPanel::new();
    panel.set_player(1);
    let mut list = DrawList::default();
    panel.draw(&Ui::default(), &mut list, 0, &manifest(), &map);
    assert_eq!(
        labels(&list),
        [
            "action: KeyJ or Mouse Left",
            "aim: Pad RightX/RightY",
            "move_x: -KeyA +DragX -Pinch",
            "P2",
            "Reset",
            "Back",
        ]
    );
}
