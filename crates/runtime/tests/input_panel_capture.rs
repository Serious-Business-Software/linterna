//! The controls panel captures the next fresh input for a slot, resets one player and closes.

use game::{Inputs, Ui, buttons};
use runtime::input::{
    ActionManifest, AxisSlot, Binding, ControlsPanel, DigitalSource, KeyCode, PadButton, PanelEdit,
    RecordedControl,
};

fn manifest() -> ActionManifest {
    ActionManifest {
        targets: [
            ("action", RecordedControl::Button(0)),
            ("aim", RecordedControl::Aim),
            ("move_x", RecordedControl::Axis(AxisSlot::X)),
        ]
        .into_iter()
        .map(|(name, target)| (name.to_owned(), target))
        .collect(),
        defaults: Default::default(),
        stick_deadzone: 0.25,
    }
}

fn control(x: i8, y: i8, buttons: u16) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].axis = [x, y];
    inputs.players[0].buttons = buttons;
    inputs
}

struct Driver {
    panel: ControlsPanel,
    ui: Ui,
    previous: Inputs,
}

impl Driver {
    fn new() -> Self {
        Self {
            panel: ControlsPanel::new(),
            ui: Ui::default(),
            previous: Inputs::default(),
        }
    }

    fn tick(&mut self, inputs: Inputs, pressed: &[DigitalSource]) -> Option<PanelEdit> {
        let edit = self
            .panel
            .tick(&mut self.ui, &inputs, &self.previous, &manifest(), pressed);
        self.previous = inputs;
        edit
    }

    fn idle(&mut self) -> Option<PanelEdit> {
        self.tick(control(0, 0, 0), &[])
    }

    /// A new confirm press and its release, returning whatever the press did.
    fn confirm(&mut self) -> Option<PanelEdit> {
        let edit = self.tick(control(0, 0, buttons::START), &[]);
        assert!(self.tick(control(0, 0, 0), &[]).is_none());
        edit
    }

    fn down(&mut self, steps: usize) {
        for _ in 0..steps {
            assert!(self.tick(control(0, -1, 0), &[]).is_none());
            assert!(self.idle().is_none());
        }
    }
}

fn key(code: KeyCode) -> DigitalSource {
    DigitalSource::Key(code)
}

#[test]
fn a_confirm_on_a_row_captures_the_next_fresh_press() {
    let mut driver = Driver::new();
    assert!(!driver.panel.capturing());
    assert!(driver.confirm().is_none());
    assert!(driver.panel.capturing());
    assert!(driver.idle().is_none());
    assert_eq!(
        driver.tick(control(0, 0, 0), &[key(KeyCode::KeyE)]),
        Some(PanelEdit::Bind {
            player: 0,
            action: "action".into(),
            binding: Binding::Button(vec![key(KeyCode::KeyE)]),
        })
    );
    assert!(!driver.panel.capturing());
    assert!(
        driver
            .tick(control(0, 0, 0), &[key(KeyCode::KeyE)])
            .is_none()
    );
}

#[test]
fn the_press_that_starts_capture_is_never_bound() {
    let mut driver = Driver::new();
    let mut press = Inputs::default();
    press.players[0].buttons = buttons::START;
    assert!(driver.tick(press, &[key(KeyCode::KeyE)]).is_none());
    assert!(driver.panel.capturing());
    assert!(driver.idle().is_none());
    assert!(driver.panel.capturing());
    assert_eq!(
        driver.tick(control(0, 0, 0), &[key(KeyCode::KeyE)]),
        Some(PanelEdit::Bind {
            player: 0,
            action: "action".into(),
            binding: Binding::Button(vec![key(KeyCode::KeyE)]),
        })
    );
}

#[test]
fn an_axis_row_binds_its_capture_to_the_positive_side() {
    let mut driver = Driver::new();
    driver.down(2);
    assert!(driver.confirm().is_none());
    assert!(driver.panel.capturing());
    let press = [DigitalSource::Pad(PadButton::South)];
    assert_eq!(
        driver.tick(control(0, 0, 0), &press),
        Some(PanelEdit::Bind {
            player: 0,
            action: "move_x".into(),
            binding: Binding::Axis {
                negative: vec![],
                positive: press.to_vec(),
                analog: vec![],
            },
        })
    );
}

#[test]
fn an_aim_row_waits_for_an_input_it_can_use() {
    let mut driver = Driver::new();
    driver.down(1);
    assert!(driver.confirm().is_none());
    for source in [key(KeyCode::KeyE), DigitalSource::Tap] {
        assert!(driver.tick(control(0, 0, 0), &[source]).is_none());
        assert!(driver.panel.capturing());
    }
}

#[test]
fn player_reset_and_close_are_reported() {
    let mut driver = Driver::new();
    assert_eq!(driver.panel.player(), 0);
    driver.down(3);
    assert!(driver.confirm().is_none());
    assert_eq!(driver.panel.player(), 1);
    driver.down(1);
    assert_eq!(driver.confirm(), Some(PanelEdit::Reset { player: 1 }));
    driver.down(1);
    assert_eq!(driver.confirm(), Some(PanelEdit::Close));
    driver.down(1);
    assert!(driver.confirm().is_none());
    assert!(driver.panel.capturing());
    driver.down(5);
    assert_eq!(driver.confirm(), Some(PanelEdit::Close));
    assert!(!driver.panel.capturing());
    assert_eq!(driver.tick(control(0, 0, 0), &[key(KeyCode::KeyE)]), None);
}
