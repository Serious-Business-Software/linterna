//! Resize and fold contract in the browser: when the page's window changes, its touches let go of the widgets, the
//! controls and the pointer, and what was tapped under the old size plays nowhere.

use game::platform::TouchMode;
use game::{ConfigError, Game, Inputs, StateHasher, TickCtx};
use runtime::input::{CanvasMetrics, DeviceEvent, HostEvent, KeyCode, MouseButton, TouchPhase};
use web::touch::{BrowserTouch, TouchQueue};
use web::touch_controls::{Finger, WebTouchControls};

const OLD: CanvasMetrics = CanvasMetrics {
    css: [640., 360.],
    drawable: [1280, 720],
};
const NEW: CanvasMetrics = CanvasMetrics {
    css: [360., 640.],
    drawable: [720, 1280],
};

fn touch(queue: &mut TouchQueue, phase: TouchPhase, id: i32, client: [f32; 2]) {
    queue.touch(phase, &[BrowserTouch { id, client }], [0., 0.]);
}

fn drained(queue: &mut TouchQueue) -> Vec<DeviceEvent> {
    let mut out = Vec::new();
    queue.drain(&mut out);
    out.into_iter()
        .map(|event| match event {
            HostEvent::Device(event) => event,
            other => panic!("{other:?} is not a device's"),
        })
        .collect()
}

fn phases(events: &[DeviceEvent]) -> Vec<(u64, TouchPhase)> {
    events
        .iter()
        .map(|event| match event {
            DeviceEvent::Touch { id, phase, .. } => (*id, *phase),
            other => panic!("{other:?} is not a touch"),
        })
        .collect()
}

#[test]
fn touches_that_were_told_are_canceled_and_new_ones_forgotten() {
    let mut queue = TouchQueue::new(OLD);
    touch(&mut queue, TouchPhase::Start, 1, [100., 100.]);
    touch(&mut queue, TouchPhase::Start, 2, [200., 100.]);
    drained(&mut queue);
    // One goes on, one lifts, one lands and one taps, all before the next frame.
    touch(&mut queue, TouchPhase::Move, 1, [110., 100.]);
    touch(&mut queue, TouchPhase::End, 2, [200., 100.]);
    touch(&mut queue, TouchPhase::Start, 3, [300., 100.]);
    touch(&mut queue, TouchPhase::Start, 4, [310., 100.]);
    touch(&mut queue, TouchPhase::End, 4, [310., 100.]);
    queue.set_metrics(NEW);
    queue.let_go();
    let cancel = TouchPhase::Cancel;
    assert_eq!(phases(&drained(&mut queue)), [(1, cancel), (2, cancel)]);
    // The first is still on the glass, and nobody hears of it until it lands again.
    touch(&mut queue, TouchPhase::Move, 1, [120., 100.]);
    touch(&mut queue, TouchPhase::End, 1, [120., 100.]);
    assert_eq!(drained(&mut queue), []);
    touch(&mut queue, TouchPhase::Start, 1, [120., 100.]);
    assert_eq!(phases(&drained(&mut queue)), [(1, TouchPhase::Start)]);
}

#[test]
fn the_pointer_of_a_page_leaves_before_its_release() {
    for mut queue in [
        TouchQueue::pointer(OLD),
        TouchQueue::pinch(OLD),
        TouchQueue::with_fingers(OLD),
    ] {
        touch(&mut queue, TouchPhase::Start, 1, [100., 100.]);
        drained(&mut queue);
        queue.let_go();
        let release = DeviceEvent::MouseButton(MouseButton::Left, false);
        assert_eq!(drained(&mut queue), [DeviceEvent::PointerLeft, release]);
        touch(&mut queue, TouchPhase::Move, 1, [120., 100.]);
        assert_eq!(drained(&mut queue), []);
    }
}

struct Toy;

impl Game for Toy {
    type Config = ();
    type State = ();
    const NAME: &'static str = "Toy";
    const TICK_RATE: u32 = 60;
    const TOUCH: TouchMode = TouchMode::Controls;
    fn init(_: &(), _: u32) -> Result<(), ConfigError> {
        Ok(())
    }
    fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}
    fn hash(_: &(), _: &mut StateHasher) {}
}

#[test]
fn a_held_control_and_a_widgets_finger_both_let_go() {
    let mut controls = WebTouchControls::for_game::<Toy>(true, None);
    let keys = |controls: &mut WebTouchControls| {
        let mut out = Vec::new();
        controls.drain(&mut out);
        out
    };
    let start = [640., 60.];
    controls.contact((1, TouchPhase::Start, start), false, |_| false);
    controls.contact((2, TouchPhase::Start, [300., 300.]), false, |_| true);
    assert_eq!(
        keys(&mut controls),
        [DeviceEvent::Key(KeyCode::Space, true)]
    );
    controls.let_go();
    assert_eq!(
        keys(&mut controls),
        [DeviceEvent::Key(KeyCode::Space, false)]
    );
    // The cancels of the page's queue follow; the widgets need theirs.
    let cancel = |controls: &mut WebTouchControls, id| {
        controls.contact((id, TouchPhase::Cancel, [0., 0.]), false, |_| false)
    };
    assert_eq!(cancel(&mut controls, 2), Finger::Game);
    // The input and the widgets were told that the control's finger landed, so its cancel is theirs too.
    assert_eq!(cancel(&mut controls, 1), Finger::Controls);
    assert_eq!(keys(&mut controls), []);
    let again = controls.contact((1, TouchPhase::Start, start), false, |_| false);
    assert_eq!(again, Finger::Controls);
    assert_eq!(
        keys(&mut controls),
        [DeviceEvent::Key(KeyCode::Space, true)]
    );
}

#[test]
fn a_cancel_stays_with_the_adjusting_screen_while_it_is_open() {
    let mut controls = WebTouchControls::for_game::<Toy>(true, None);
    let touch = |controls: &mut WebTouchControls, phase| {
        controls.contact((1, phase, [640., 60.]), false, |_| false)
    };
    touch(&mut controls, TouchPhase::Start);
    controls.desk.request();
    assert!(controls.desk.is_adjusting());
    assert_eq!(touch(&mut controls, TouchPhase::Cancel), Finger::Adjusting);
}
