//! DOM glue for canvas touch capture.

use std::cell::RefCell;
use std::rc::Rc;

use game::Finger;
use game::platform::TouchMode;
use runtime::input::{CanvasMetrics, ContactId, HostEvent};
use runtime::runner_ui::RunnerUi;
use wasm_bindgen::JsCast;
use wasm_bindgen::JsValue;
use wasm_bindgen::closure::Closure;
use web_sys::{Event, EventTarget, HtmlCanvasElement, PointerEvent, TouchList};

use super::{BrowserTouch, TouchQueue, event_phase};

const TOUCH_EVENTS: [&str; 4] = ["touchstart", "touchmove", "touchend", "touchcancel"];

struct Listener {
    target: EventTarget,
    kind: &'static str,
    callback: Closure<dyn FnMut(Event)>,
}

fn metrics(canvas: &HtmlCanvasElement) -> CanvasMetrics {
    let rect = canvas.get_bounding_client_rect();
    CanvasMetrics::new(
        [rect.width() as f32, rect.height() as f32],
        [canvas.width(), canvas.height()],
    )
}

fn changed(event: &web_sys::TouchEvent) -> Vec<BrowserTouch> {
    let list: TouchList = event.changed_touches();
    (0..list.length())
        .filter_map(|index| list.get(index))
        .map(|touch| BrowserTouch {
            id: touch.identifier(),
            client: [touch.client_x() as f32, touch.client_y() as f32],
        })
        .collect()
}

/// Canvas touch capture: the listeners and the queue they feed.
///
/// Dropping it removes every listener it attached.
pub struct CanvasTouch {
    queue: Rc<RefCell<TouchQueue>>,
    listeners: Vec<Listener>,
}

impl CanvasTouch {
    /// Attaches one touch path to `canvas`, with no compatibility mouse fallback. In a pointer `mode`
    /// ([`TouchMode::is_pointer`]) the first finger drives the pointer instead. The canvas takes `touch-action: none`, so
    /// fast taps and drags never zoom or scroll the page, and a finger held on a touch control selects nothing.
    pub fn attach(canvas: &HtmlCanvasElement, mode: TouchMode) -> Result<Self, JsValue> {
        let queue = match mode {
            TouchMode::Pointer => TouchQueue::pointer(metrics(canvas)),
            TouchMode::PointerAndPinch => TouchQueue::pinch(metrics(canvas)),
            TouchMode::Fingers => TouchQueue::with_fingers(metrics(canvas)),
            _ => TouchQueue::new(metrics(canvas)),
        };
        for (name, value) in [
            ("touch-action", "none"),
            ("user-select", "none"),
            ("-webkit-user-select", "none"),
            ("-webkit-touch-callout", "none"),
        ] {
            canvas.style().set_property(name, value)?;
        }
        let queue = Rc::new(RefCell::new(queue));
        let target: EventTarget = canvas.clone().into();
        let mut listeners: Vec<Listener> = Vec::new();
        for kind in TOUCH_EVENTS {
            let callback = Closure::<dyn FnMut(Event)>::new({
                let canvas = canvas.clone();
                let queue = Rc::clone(&queue);
                move |event: Event| {
                    let Some(phase) = event_phase(&event.type_()) else {
                        return;
                    };
                    let Some(touch) = event.dyn_ref::<web_sys::TouchEvent>() else {
                        return;
                    };
                    let origin = canvas.get_bounding_client_rect();
                    let origin = [origin.left() as f32, origin.top() as f32];
                    let touches = changed(touch);
                    let mut queue = queue.borrow_mut();
                    queue.set_metrics(metrics(&canvas));
                    queue.touch(phase, &touches, origin);
                }
            });
            if let Err(error) =
                target.add_event_listener_with_callback(kind, callback.as_ref().unchecked_ref())
            {
                for listener in listeners.drain(..) {
                    let _ = listener.target.remove_event_listener_with_callback(
                        listener.kind,
                        listener.callback.as_ref().unchecked_ref(),
                    );
                }
                return Err(error);
            }
            listeners.push(Listener {
                target: target.clone(),
                kind,
                callback,
            });
        }
        Ok(Self { queue, listeners })
    }

    /// Moves the queued host events into `out` in delivery order.
    pub fn drain(&self, out: &mut Vec<HostEvent>) {
        self.queue.borrow_mut().drain(out);
    }

    /// The fingers for the tick `ui` has just had.
    pub fn fingers(&self, ui: &RunnerUi) -> [Option<Finger>; 5] {
        self.queue.borrow_mut().fingers(ui)
    }

    /// See [`TouchQueue::touched`].
    pub fn touched(&self) -> bool {
        self.queue.borrow().touched()
    }

    /// Cancels every live contact, for example when the page is hidden.
    pub fn cancel(&self) {
        self.queue.borrow_mut().cancel();
    }

    /// See [`TouchQueue::let_go`].
    pub fn let_go(&self) {
        self.queue.borrow_mut().let_go();
    }

    pub fn is_live(&self, id: ContactId) -> bool {
        self.queue.borrow().is_live(id)
    }

    /// True when `event` is a pointer or mouse report that duplicates touch input.
    pub fn suppress_mouse(&self, event: &Event) -> bool {
        let pointer = event
            .dyn_ref::<PointerEvent>()
            .map(PointerEvent::pointer_type);
        self.queue.borrow().suppress_mouse(pointer.as_deref())
    }
}

impl Drop for CanvasTouch {
    fn drop(&mut self) {
        for listener in &self.listeners {
            let _ = listener.target.remove_event_listener_with_callback(
                listener.kind,
                listener.callback.as_ref().unchecked_ref(),
            );
        }
    }
}
