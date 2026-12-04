//! I-2's desktop pad lifecycle reaches the runner through the frame adapter list.

use std::collections::VecDeque;

use game::Space;
use render::present::Camera;
use runtime::bindings::ActionMap as LegacyMap;
use runtime::input::desktop::{DesktopBackend, PadInput, PadReports};
use runtime::input::{InputBackend, PadAxis, PadButton, PadId, RunnerInput, import_legacy};

struct Fake {
    reports: VecDeque<PadInput>,
    connected: Vec<PadId>,
}

impl Fake {
    fn new(connected: Vec<PadId>, reports: Vec<PadInput>) -> Self {
        Self {
            reports: reports.into(),
            connected,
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
}

fn camera() -> Camera {
    Camera::follow(fixed::WorldPos::default(), 10., 16. / 9.)
}

#[test]
fn snapshot_pads_drive_slots_through_the_runner_adapters() {
    let desktop = DesktopBackend::with_pads(Fake::new(
        vec![6, 4],
        vec![
            PadInput::Button(4, PadButton::South, true),
            PadInput::Axis(4, PadAxis::LeftX, 0.9),
            PadInput::Button(6, PadButton::South, true),
            PadInput::Axis(6, PadAxis::LeftX, -0.9),
        ],
    ));
    let mut input = RunnerInput::from_adapters(
        import_legacy(&LegacyMap::default()).unwrap(),
        [1280, 720],
        [Box::new(desktop) as Box<dyn InputBackend>],
    );
    input.begin_frame();
    assert_eq!(input.pad_for_player(0), Some(4));
    assert_eq!(input.pad_for_player(1), Some(6));

    let out = input.take_tick_inputs(&camera(), Space::World);
    assert_eq!(out.players[0].axis, [1, 0]);
    assert_eq!(out.players[1].axis, [-1, 0]);
    assert_eq!(out.players[0].buttons & 1, 1);
    assert_eq!(out.players[1].buttons & 1, 1);

    let mut again = Vec::new();
    InputBackend::drain(input.window_mut(), &mut again);
    assert!(again.is_empty());
}
