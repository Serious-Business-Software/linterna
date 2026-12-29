//! Turns browser document visibility edges into recorded inputs for the offline player.

use game::{Inputs, buttons};

/// The tab's current visibility and whether a recorded background still needs a resume.
pub struct TabLifecycle {
    hidden: bool,
    resume_pending: bool,
}

impl TabLifecycle {
    pub fn new(hidden: bool) -> Self {
        Self {
            hidden,
            resume_pending: false,
        }
    }

    pub fn hidden(&self) -> bool {
        self.hidden
    }

    /// On a real visibility change, returns the ticks to record immediately, if any. Another hide
    /// before a normal tick records the pending resume first so both background edges stay distinct.
    /// The host disables recording for playback and before a live game can tick.
    pub fn visibility_changed(
        &mut self,
        hidden: bool,
        record: bool,
    ) -> Option<[Option<Inputs>; 2]> {
        if hidden == self.hidden {
            return None;
        }
        self.hidden = hidden;
        if !hidden || !record {
            return Some([None; 2]);
        }

        let resume =
            std::mem::take(&mut self.resume_pending).then(|| lifecycle_input(buttons::RESUMED));
        Some([resume, Some(lifecycle_input(buttons::BACKGROUNDED))])
    }

    /// Call when the final background tick is recorded, before its events can replace the session.
    pub fn background_recorded(&mut self) {
        self.resume_pending = true;
    }

    /// Discards the previous run's pending input when a restart or load replaces it.
    pub fn discard_resume(&mut self) {
        self.resume_pending = false;
    }

    /// Marks the first live tick after returning to a visible tab.
    pub fn resume_on_tick(&mut self, inputs: &mut Inputs) {
        if !self.hidden && std::mem::take(&mut self.resume_pending) {
            inputs.players[0].buttons |= buttons::RESUMED;
        }
    }
}

fn lifecycle_input(button: u16) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].buttons = button;
    inputs
}

#[cfg(target_arch = "wasm32")]
pub(crate) use dom::VisibilityListener;

#[cfg(target_arch = "wasm32")]
mod dom {
    use wasm_bindgen::{JsCast, JsValue, closure::Closure};
    use web_sys::{Document, Event};
    use winit::event_loop::EventLoopProxy;

    pub(crate) struct VisibilityListener {
        document: Document,
        listener: Closure<dyn FnMut(Event)>,
    }

    impl VisibilityListener {
        pub(crate) fn attach(
            document: Document,
            proxy: EventLoopProxy<bool>,
        ) -> Result<Self, JsValue> {
            let watched = document.clone();
            let listener = Closure::<dyn FnMut(Event)>::new(move |_| {
                let _ = proxy.send_event(watched.hidden());
            });
            document.add_event_listener_with_callback(
                "visibilitychange",
                listener.as_ref().unchecked_ref(),
            )?;
            Ok(Self { document, listener })
        }
    }

    impl Drop for VisibilityListener {
        fn drop(&mut self) {
            let _ = self.document.remove_event_listener_with_callback(
                "visibilitychange",
                self.listener.as_ref().unchecked_ref(),
            );
        }
    }
}
