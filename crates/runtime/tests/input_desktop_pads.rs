//! Desktop pad lifecycle, stable slots, and the shared deadzone boundaries.

#[allow(dead_code)]
mod input_resolver;

use std::collections::VecDeque;

use fixed::WorldPos;
use game::{Inputs, Space};
use input_resolver::manifest;
use render::present::Camera;
use runtime::input::desktop::{
    DesktopBackend, DesktopPads, PadInput, PadReports, initial_connects, translate_pad,
};
use runtime::input::{
    ActionMap, DefaultResolver, DeviceEvent as D, HostEvent as H, InputBackend, KeyCode, LiveInput,
    MouseButton, PadAxis, PadButton, PadId,
};

const VIEWPORT: [u32; 2] = [1280, 720];

fn live() -> LiveInput {
    LiveInput::new(
        ActionMap::from_profile(&manifest(), &Default::default()).unwrap(),
        VIEWPORT,
    )
}

fn camera() -> Camera {
    Camera::follow(WorldPos::default(), 10., 16. / 9.)
}

fn tick(live: &mut LiveInput, events: &[H]) -> Inputs {
    live.ingest(events);
    live.sample(&DefaultResolver, &camera(), Space::Screen)
}

struct Fake {
    reports: VecDeque<PadInput>,
    connected: Vec<PadId>,
    force_feedback: Vec<PadId>,
}

impl Fake {
    fn new(connected: Vec<PadId>, reports: Vec<PadInput>) -> Self {
        Self {
            reports: reports.into(),
            connected,
            force_feedback: Vec::new(),
        }
    }
}

impl PadReports for Fake {
    fn next_report(&mut self) -> Option<PadInput> {
        self.reports.pop_front()
    }

    fn connected(&self) -> Vec<PadId> {
        self.connected.clone()
    }

    fn supports_force_feedback(&self, pad: PadId) -> bool {
        self.force_feedback.contains(&pad)
    }
}

#[test]
fn pad_reports_translate_with_contract_axis_rules() {
    assert_eq!(
        translate_pad(PadInput::Connected(3)),
        Some(D::PadConnected(3))
    );
    assert_eq!(
        translate_pad(PadInput::Disconnected(3)),
        Some(D::PadDisconnected(3))
    );
    assert_eq!(
        translate_pad(PadInput::Button(3, PadButton::South, true)),
        Some(D::PadButton(3, PadButton::South, true))
    );
    assert_eq!(
        translate_pad(PadInput::Button(3, PadButton::LeftTrigger, false)),
        Some(D::PadButton(3, PadButton::LeftTrigger, false))
    );
    for (raw, expected) in [
        (0.5, 0.5),
        (1.5, 1.0),
        (-9.0, -1.0),
        (f32::NAN, 0.0),
        (f32::INFINITY, 0.0),
    ] {
        assert_eq!(
            translate_pad(PadInput::Axis(3, PadAxis::RightY, raw)),
            Some(D::PadAxis(3, PadAxis::RightY, expected)),
            "raw {raw}"
        );
    }
}

#[test]
fn initial_snapshot_sorts_backend_ids() {
    assert_eq!(
        initial_connects([9, 2, 5, 2]),
        vec![D::PadConnected(2), D::PadConnected(5), D::PadConnected(9),]
    );
    assert_eq!(initial_connects([]), Vec::new());
}

#[test]
fn snapshot_connects_reach_sorted_stable_slots() {
    let mut backend = DesktopBackend::with_pads(Fake::new(
        vec![6, 4],
        vec![PadInput::Button(4, PadButton::South, true)],
    ));
    let mut events = Vec::new();
    backend.drain(&mut events);
    assert_eq!(
        events,
        vec![
            H::Device(D::PadConnected(4)),
            H::Device(D::PadConnected(6)),
            H::Device(D::PadButton(4, PadButton::South, true)),
        ]
    );

    let mut live = live();
    let out = tick(&mut live, &events);
    assert_eq!(live.pad_for_player(0), Some(4));
    assert_eq!(live.pad_for_player(1), Some(6));
    assert_eq!(live.pad_for_player(2), None);
    assert_eq!(out.players[0].buttons, 1);
    assert_eq!(out.players[1].buttons, 0);
}

#[test]
fn stable_slots_promote_the_oldest_waiting_pad() {
    let mut live = live();
    tick(
        &mut live,
        &[
            H::Device(D::PadConnected(7)),
            H::Device(D::PadConnected(3)),
            H::Device(D::PadConnected(5)),
            H::Device(D::PadConnected(1)),
            H::Device(D::PadConnected(8)),
        ],
    );
    assert_eq!(
        [0, 1, 2, 3].map(|slot| live.pad_for_player(slot)),
        [Some(7), Some(3), Some(5), Some(1)]
    );

    tick(&mut live, &[H::Device(D::PadDisconnected(3))]);
    assert_eq!(
        [0, 1, 2, 3].map(|slot| live.pad_for_player(slot)),
        [Some(7), Some(8), Some(5), Some(1)]
    );

    let out = tick(
        &mut live,
        &[
            H::Device(D::PadAxis(3, PadAxis::LeftX, 1.0)),
            H::Device(D::PadButton(3, PadButton::South, true)),
        ],
    );
    assert_eq!(out.players.map(|player| player.axis[0]), [0; 4]);
    assert_eq!(out.players.map(|player| player.buttons), [0; 4]);
}

#[test]
fn pad_axes_use_the_contract_deadzone() {
    let mut live = live();
    tick(&mut live, &[H::Device(D::PadConnected(1))]);
    for (value, expected) in [
        (0.25, 0),
        (0.2501, 1),
        (-0.25, 0),
        (-0.2501, -1),
        (1.0, 1),
        (4.0, 1),
        (f32::NAN, 0),
    ] {
        let out = tick(
            &mut live,
            &[H::Device(D::PadAxis(1, PadAxis::LeftX, value))],
        );
        assert_eq!(out.players[0].axis[0], expected, "value {value}");
    }
    let out = tick(&mut live, &[H::Device(D::PadAxis(1, PadAxis::LeftY, 0.9))]);
    assert_eq!(out.players[0].axis[1], 1);
}

#[test]
fn two_pads_drive_two_players() {
    let mut live = live();
    let out = tick(
        &mut live,
        &[
            H::Device(D::PadConnected(9)),
            H::Device(D::PadConnected(2)),
            H::Device(D::Key(KeyCode::KeyD, true)),
            H::Device(D::Pointer([640.0, 360.0])),
            H::Device(D::MouseButton(MouseButton::Left, true)),
            H::Device(D::PadAxis(9, PadAxis::LeftX, 1.0)),
            H::Device(D::PadAxis(2, PadAxis::LeftX, -1.0)),
            H::Device(D::PadButton(9, PadButton::South, true)),
            H::Device(D::PadButton(2, PadButton::South, true)),
        ],
    );
    assert_eq!(live.pad_for_player(0), Some(9));
    assert_eq!(live.pad_for_player(1), Some(2));
    assert_eq!(out.players[0].axis, [1, 0]);
    assert_eq!(out.players[1].axis, [-1, 0]);
    assert_eq!(out.players[0].buttons, 1);
    assert_eq!(out.players[1].buttons, 1);
    assert!(out.mouse.is_some());
}

#[test]
fn desktop_pads_report_force_feedback_support() {
    let mut fake = Fake::new(vec![4, 6], Vec::new());
    fake.force_feedback.push(6);
    let pads = DesktopPads::new(fake);
    assert!(!pads.supports_force_feedback(4));
    assert!(pads.supports_force_feedback(6));
    assert!(!pads.supports_force_feedback(8));
}
