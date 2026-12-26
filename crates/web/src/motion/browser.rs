//! DOM glue for motion events, and the question an iPhone's browser asks the player first.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use js_sys::{Function, Promise, Reflect};
use runtime::input::MotionSampler;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{DeviceMotionEvent, DeviceOrientationEvent, Event};

use super::{WebMotion, screen_turn};

/// One listener on the window, removed when dropped.
struct Listener {
    kind: &'static str,
    callback: Closure<dyn FnMut(Event)>,
}

impl Listener {
    fn new(kind: &'static str, callback: impl FnMut(Event) + 'static) -> Option<Listener> {
        let callback = Closure::<dyn FnMut(Event)>::new(callback);
        web_sys::window()?
            .add_event_listener_with_callback(kind, callback.as_ref().unchecked_ref())
            .ok()?;
        Some(Listener { kind, callback })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        if let Some(window) = web_sys::window() {
            let _ = window.remove_event_listener_with_callback(
                self.kind,
                self.callback.as_ref().unchecked_ref(),
            );
        }
    }
}

type Listeners = RefCell<Vec<Listener>>;

/// The page's motion events, for a game with `Game::MOTION`.
pub struct MotionSensor {
    motion: Rc<RefCell<WebMotion>>,
    /// The motion listeners, or before the player has answered, the one that waits for a touch to ask.
    _listeners: Rc<Listeners>,
}

impl MotionSensor {
    /// Listens at once where the browser needs no yes from the player, and otherwise after a touch and a yes. `None` on
    /// a page that is not secure, where browsers give no motion.
    pub fn start() -> Option<MotionSensor> {
        let asked = Rc::new(Cell::new(false));
        if !web_sys::window()?.is_secure_context() {
            web_sys::console::warn_1(&"motion needs a page served over https".into());
            return None;
        }
        let motion = Rc::new(RefCell::new(WebMotion::default()));
        let listeners = Rc::new(RefCell::new(Vec::new()));
        let (heard, waiting) = (Rc::clone(&motion), Rc::downgrade(&listeners));
        let ask = move || ask(&asked, &heard, &waiting);
        // With no touch yet, a browser that already has its answer gives it and any other refuses to ask.
        ask();
        // A finger lifting is what a browser takes as the player's own act; a finger landing is not.
        let touch = Listener::new("touchend", move |_| ask());
        listeners.borrow_mut().extend(touch);
        Some(MotionSensor {
            motion,
            _listeners: listeners,
        })
    }

    /// Tells `sampler` how the screen is turned now, and what was reported since the last call.
    pub fn read(&self, sampler: &mut MotionSampler) {
        if let Some(turn) = screen_angle().and_then(screen_turn) {
            sampler.set_turn(turn);
        }
        if let Some(reading) = self.motion.borrow_mut().reading() {
            sampler.read(reading);
        }
    }

    /// The page is in the background, or back from it.
    pub fn rest(&self) {
        self.motion.borrow_mut().rest();
    }
}

/// Asks the browser for motion unless it has answered, and listens after a yes.
fn ask(asked: &Rc<Cell<bool>>, motion: &Rc<RefCell<WebMotion>>, waiting: &Weak<Listeners>) {
    if asked.replace(true) {
        return;
    }
    // Both questions go out during the touch; an iPhone shows the player one.
    let answers: Vec<JsFuture> = questions()
        .into_iter()
        .filter_map(|(class, ask)| ask.call0(&class).ok()?.dyn_into::<Promise>().ok())
        .map(JsFuture::from)
        .collect();
    let (asked, motion, waiting) = (Rc::clone(asked), Rc::clone(motion), waiting.clone());
    wasm_bindgen_futures::spawn_local(async move {
        // An older browser has nothing to ask.
        let (mut granted, mut answered) = (answers.is_empty(), answers.is_empty());
        for answer in answers {
            if let Ok(answer) = answer.await {
                answered = true;
                granted |= answer.as_string().as_deref() == Some("granted");
            }
        }
        if granted && let Some(listeners) = waiting.upgrade() {
            *listeners.borrow_mut() = listen(&motion);
        }
        // An error means the browser wants a touch first and asked nothing: the next one asks.
        asked.set(answered);
    });
}

fn listen(motion: &Rc<RefCell<WebMotion>>) -> Vec<Listener> {
    let (held, moved) = (Rc::clone(motion), Rc::clone(motion));
    let orientation = Listener::new("deviceorientation", move |event| {
        if let Some(event) = event.dyn_ref::<DeviceOrientationEvent>() {
            held.borrow_mut().orientation(event.beta(), event.gamma());
        }
    });
    let motion = Listener::new("devicemotion", move |event| {
        if let Some(event) = event.dyn_ref::<DeviceMotionEvent>() {
            let rate = event
                .rotation_rate()
                .map_or([None; 3], |r| [r.alpha(), r.beta(), r.gamma()]);
            let push = event
                .acceleration()
                .map_or([None; 3], |a| [a.x(), a.y(), a.z()]);
            moved.borrow_mut().motion(rate, push, event.time_stamp());
        }
    });
    orientation.into_iter().chain(motion).collect()
}

/// `requestPermission` of each event class that has it, with the class to call it on.
fn questions() -> Vec<(JsValue, Function)> {
    let Some(window) = web_sys::window() else {
        return Vec::new();
    };
    ["DeviceOrientationEvent", "DeviceMotionEvent"]
        .into_iter()
        .filter_map(|class| {
            let class = Reflect::get(&window, &class.into()).ok()?;
            let ask = Reflect::get(&class, &"requestPermission".into()).ok()?;
            Some((class, ask.dyn_into().ok()?))
        })
        .collect()
}

/// `screen.orientation.angle`, or `window.orientation` in a browser too old to have it.
pub(crate) fn screen_angle() -> Option<i32> {
    let window = JsValue::from(web_sys::window()?);
    let number = |path: &[&str]| {
        let get = |at: JsValue, key: &&str| Reflect::get(&at, &(*key).into()).ok();
        path.iter().try_fold(window.clone(), get)?.as_f64()
    };
    let angle = number(&["screen", "orientation", "angle"]).or_else(|| number(&["orientation"]));
    angle.map(|angle| angle as i32)
}
