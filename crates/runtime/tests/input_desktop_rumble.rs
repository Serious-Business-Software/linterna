//! Desktop force feedback: targeting, unsupported and disconnected pads, and blur stops.

#[allow(dead_code)]
mod input_resolver;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use fixed::WorldPos;
use game::{Inputs, Space};
use input_resolver::manifest;
use render::present::Camera;
use runtime::input::desktop::{
    DesktopBackend, PadInput, PadReports, RumbleRouter, RumbleSink, WindowInput,
};
use runtime::input::{
    ActionMap, DefaultResolver, DeviceEvent as D, HostEvent as H, InputBackend, LiveInput,
    PadButton, PadId, Rumble, RumbleError,
};

const VIEWPORT: [u32; 2] = [1280, 720];

struct Output(Rc<RefCell<Vec<(PadId, Rumble)>>>);

impl Clone for Output {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

fn output() -> Output {
    Output(Rc::new(RefCell::new(Vec::new())))
}

impl RumbleSink for Output {
    fn play(&mut self, pad: PadId, effect: Rumble) -> Result<(), RumbleError> {
        self.0.borrow_mut().push((pad, effect));
        Ok(())
    }
}

struct Fake {
    reports: VecDeque<PadInput>,
    connected: Vec<PadId>,
    force_feedback: Vec<PadId>,
}

impl Fake {
    fn new(connected: Vec<PadId>, force_feedback: Vec<PadId>) -> Self {
        Self {
            reports: VecDeque::new(),
            connected,
            force_feedback,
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

fn effect() -> Rumble {
    Rumble {
        low: 100,
        high: 200,
        duration_ms: 50,
    }
}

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

#[test]
fn rumble_targets_the_assigned_pad_only() {
    let out = output();
    let mut router = RumbleRouter::new(out.clone());
    router.connect(4, true);
    router.connect(6, true);
    assert_eq!(router.submit(4, effect()), Ok(()));
    assert_eq!(router.submit(6, effect()), Ok(()));
    assert_eq!(*out.0.borrow(), vec![(4, effect()), (6, effect())]);

    let mut live = live();
    tick(&mut live, &[H::Device(D::PadConnected(4))]);
    let assigned = live.pad_for_player(0).unwrap();
    assert_eq!(assigned, 4);
    assert_eq!(router.submit(assigned, effect()), Ok(()));
}

#[test]
fn unsupported_disconnected_and_inert_pads_report_without_output() {
    let out = output();
    let mut router = RumbleRouter::new(out.clone());
    router.connect(4, false);
    assert_eq!(router.submit(4, effect()), Err(RumbleError::Unsupported));
    assert_eq!(router.submit(9, effect()), Err(RumbleError::Disconnected));
    assert!(out.0.borrow().is_empty());

    let mut inert = RumbleRouter::inert();
    inert.connect(4, true);
    assert_eq!(inert.submit(4, effect()), Err(RumbleError::Unavailable));
    assert_eq!(inert.submit(9, effect()), Err(RumbleError::Unavailable));
}

#[test]
fn blur_stops_effects_and_disconnect_clears_output() {
    let out = output();
    let mut router = RumbleRouter::new(out.clone());
    router.connect(4, true);
    router.connect(6, false);
    router.set_focused(false);
    assert_eq!(*out.0.borrow(), vec![(4, Rumble::default())]);
    out.0.borrow_mut().clear();

    assert_eq!(router.submit(4, Rumble::default()), Ok(()));
    assert_eq!(*out.0.borrow(), vec![(4, Rumble::default())]);
    out.0.borrow_mut().clear();

    router.disconnect(4);
    assert_eq!(*out.0.borrow(), vec![(4, Rumble::default())]);
    assert_eq!(router.submit(4, effect()), Err(RumbleError::Disconnected));
}

#[test]
fn desktop_backend_routes_rumble_from_its_pad_source() {
    let out = output();
    let mut backend = DesktopBackend::with_rumble(out.clone());
    backend.set_pads(Fake::new(vec![4, 6], vec![6]));

    let mut events = Vec::new();
    backend.drain(&mut events);
    assert_eq!(
        events,
        vec![H::Device(D::PadConnected(4)), H::Device(D::PadConnected(6))]
    );
    assert_eq!(backend.rumble(4, effect()), Err(RumbleError::Unsupported));
    assert_eq!(backend.rumble(6, effect()), Ok(()));
    assert_eq!(*out.0.borrow(), vec![(6, effect())]);

    assert!(backend.push(WindowInput::Focus(false)));
    assert_eq!(*out.0.borrow(), vec![(6, effect()), (6, Rumble::default())]);
}

#[test]
fn rumble_is_output_only() {
    let mut live = live();
    let baseline = tick(
        &mut live,
        &[
            H::Device(D::PadConnected(4)),
            H::Device(D::PadButton(4, PadButton::South, true)),
        ],
    );
    let out = output();
    let mut router = RumbleRouter::new(out.clone());
    router.connect(4, true);
    assert_eq!(router.submit(4, effect()), Ok(()));
    assert_eq!(router.submit(5, effect()), Err(RumbleError::Disconnected));
    assert_eq!(tick(&mut live, &[]), baseline);
    assert_eq!(*out.0.borrow(), vec![(4, effect())]);
}
