//! `TouchMode::Fingers` in the browser (PH-9): a page's touches reach `Inputs::fingers` in screen space, the first one
//! is also the pointer, and a widget or the game gets a tap, never both.

use game::platform::TouchMode;
use game::widget::{Anchor, Place, Size};
use game::{
    ConfigError, Finger, Game, Inputs, StateHasher, TickCtx, UiAction, UiState, UiTree, WidgetId,
};
use runtime::input::{CanvasMetrics, DeviceEvent, HostEvent, MouseButton, TouchPhase};
use runtime::runner_ui::RunnerUi;
use web::touch::{BrowserTouch, TouchQueue};

/// A page that shows a 1280 by 720 game on a canvas of half that size in CSS pixels, 8 pixels in from its corner.
const DRAWABLE: [u32; 2] = [1280, 720];
const ORIGIN: [f32; 2] = [8.0, 8.0];
/// On the button, and clear of it, in the page's pixels.
const BUTTON: [f32; 2] = [58.0, 38.0];
const FIELD: [f32; 2] = [508.0, 308.0];
const JUMP: WidgetId = WidgetId::of("jump", 0);

/// A game with one button in the top left corner.
struct Pad;

impl Game for Pad {
    type Config = ();
    type State = UiState;
    const NAME: &'static str = "pad";
    const TICK_RATE: u32 = 60;
    const TOUCH: TouchMode = TouchMode::Fingers;

    fn init(_: &(), _: u32) -> Result<UiState, ConfigError> {
        Ok(UiState::default())
    }

    fn tick(_: &mut UiState, _: &Inputs, _: &mut TickCtx) {}

    fn hash(_: &UiState, _: &mut StateHasher) {}

    fn ui(state: &UiState, ui: &mut UiTree) {
        ui.begin(state);
        ui.screen(
            WidgetId::of("hud", 0),
            Place::screen(Anchor::TopLeft),
            |n| {
                n.button(JUMP, "Jump")
                    .width(Size::Px(300))
                    .height(Size::Px(200));
            },
        );
    }
}

struct Page {
    queue: TouchQueue,
    ui: RunnerUi,
    /// The left button as the page's input has it.
    down: bool,
}

impl Page {
    fn new() -> Page {
        let theme = ui::Host::new(ui::Theme::default(), None, ui::UiEnv::headless(), 60);
        Page {
            queue: TouchQueue::with_fingers(CanvasMetrics::new([640.0, 360.0], DRAWABLE)),
            ui: RunnerUi::new(theme, DRAWABLE),
            down: false,
        }
    }

    fn touch(&mut self, phase: TouchPhase, touches: &[(i32, [f32; 2])]) {
        let touches: Vec<BrowserTouch> = touches
            .iter()
            .map(|&(id, client)| BrowserTouch { id, client })
            .collect();
        self.queue.touch(phase, &touches, ORIGIN);
    }

    fn frame(&mut self) {
        let mut events = Vec::new();
        self.queue.drain(&mut events);
        for event in &events {
            if let HostEvent::Device(DeviceEvent::MouseButton(MouseButton::Left, down)) = event {
                self.down = *down;
            }
        }
        self.ui.ingest(&events, DRAWABLE);
    }

    fn tick(&mut self) -> Inputs {
        let mut inputs = Inputs {
            mouse: Some(game::MouseInput {
                buttons: u8::from(self.down) * game::mouse_buttons::LEFT,
                ..Default::default()
            }),
            ..Inputs::default()
        };
        self.ui.tick::<Pad>(&UiState::default(), &mut inputs);
        inputs.fingers = self.queue.fingers(&self.ui);
        inputs
    }

    fn frame_tick(&mut self) -> Inputs {
        self.frame();
        self.tick()
    }
}

fn at(x: i16, y: i16) -> Option<Finger> {
    Some(Finger { pos: [x, y] })
}

#[test]
fn two_fingers_in_one_page_event_take_two_places() {
    let mut page = Page::new();
    page.touch(TouchPhase::Start, &[(0, FIELD), (1, [328.0, 188.0])]);
    let inputs = page.frame_tick();
    let want = [at(1000, 600), at(640, 360), None, None, None];
    assert_eq!(inputs.fingers, want);
    assert!(
        inputs.mouse.unwrap().buttons != 0,
        "the first is the pointer"
    );
    page.touch(TouchPhase::Move, &[(1, [338.0, 188.0])]);
    assert_eq!(page.frame_tick().fingers[1], at(660, 360));
    page.touch(TouchPhase::End, &[(0, FIELD)]);
    let inputs = page.frame_tick();
    assert_eq!(inputs.fingers, [None, at(660, 360), None, None, None]);
    assert_eq!(inputs.mouse.unwrap().buttons, 0);
}

#[test]
fn a_tap_reaches_the_widget_or_the_game() {
    let mut page = Page::new();
    page.touch(TouchPhase::Start, &[(0, BUTTON)]);
    page.touch(TouchPhase::End, &[(0, BUTTON)]);
    page.frame();
    page.frame();
    let first = page.tick().fingers;
    let inputs = page.frame_tick();
    assert_eq!(inputs.ui, Some(UiAction::Activate(JUMP)));
    assert_eq!([first, inputs.fingers], [[None; 5]; 2]);
    page.touch(TouchPhase::Start, &[(0, FIELD)]);
    page.touch(TouchPhase::End, &[(0, FIELD)]);
    page.frame();
    page.frame();
    assert_eq!(page.tick().fingers[0], at(1000, 600));
    assert_eq!(page.frame_tick().fingers, [None; 5], "one tick had it");
}

#[test]
fn a_hidden_page_empties_every_place() {
    let mut page = Page::new();
    page.touch(TouchPhase::Start, &[(0, FIELD), (1, BUTTON)]);
    page.frame_tick();
    page.queue.cancel();
    page.touch(TouchPhase::Move, &[(0, FIELD), (1, FIELD)]);
    let inputs = page.frame_tick();
    assert_eq!(inputs.fingers, [None; 5]);
    assert_eq!(inputs.mouse.unwrap().buttons, 0);
    page.touch(TouchPhase::End, &[(0, FIELD), (1, FIELD)]);
    page.touch(TouchPhase::Start, &[(2, FIELD)]);
    assert_eq!(page.frame_tick().fingers[0], at(1000, 600));
}

#[test]
fn a_touchcancel_lets_go_of_every_finger() {
    let mut page = Page::new();
    page.touch(TouchPhase::Start, &[(0, FIELD), (1, BUTTON)]);
    page.frame_tick();
    page.touch(TouchPhase::Cancel, &[(1, BUTTON)]);
    let inputs = page.frame_tick();
    assert_eq!(inputs.fingers, [None; 5]);
    assert_eq!(inputs.mouse.unwrap().buttons, 0);
}

#[test]
fn the_other_touch_modes_give_no_fingers() {
    let mut page = Page::new();
    let metrics = CanvasMetrics::new([640.0, 360.0], DRAWABLE);
    for queue in [
        TouchQueue::new(metrics),
        TouchQueue::pointer(metrics),
        TouchQueue::pinch(metrics),
    ] {
        page.queue = queue;
        page.touch(TouchPhase::Start, &[(0, FIELD)]);
        assert_eq!(page.frame_tick().fingers, [None; 5]);
    }
}
