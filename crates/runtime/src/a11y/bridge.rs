//! Lazy, panic-guarded wrapper around `accesskit_winit::Adapter`. Disabled cleanly when the
//! `screen-reader` feature is off, on `wasm32`, or after any OS/FFI panic (logging once per runner).

#[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
use super::{BoundsTransform, to_tree_update};
#[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
use std::panic::{AssertUnwindSafe, catch_unwind};
#[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
use ui::a11y::A11yTree;
#[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
use winit::event::WindowEvent;
#[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
#[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
use winit::window::Window;

#[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
fn log_error(msg: &str) {
    eprintln!("{msg}");
    #[cfg(target_os = "android")]
    android_native::app::log_error(msg);
}

/// Manages one window's native AccessKit adapter and dirty-checked tree pushes.
#[derive(Default)]
pub struct Bridge {
    #[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
    adapter: Option<accesskit_winit::Adapter>,
    active: bool,
    disabled: bool,
    #[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
    logged_once: bool,
    #[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
    last_tree: Option<A11yTree>,
    #[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
    last_xform: Option<BoundsTransform>,
}

impl Bridge {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn new_disabled() -> Self {
        Self {
            disabled: true,
            ..Self::default()
        }
    }

    pub fn is_active(&self) -> bool {
        self.active && !self.disabled
    }

    pub fn is_disabled(&self) -> bool {
        self.disabled
    }

    #[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
    pub fn set_active(&mut self, active: bool) {
        self.active = active && !self.disabled;
        if self.active {
            self.last_tree = None;
            self.last_xform = None;
        }
    }

    /// Drops the window adapter on suspend (Android) while retaining `logged_once` across resumes.
    #[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
    pub fn detach_window(&mut self) {
        self.adapter = None;
        self.active = false;
        self.disabled = false;
        self.last_tree = None;
        self.last_xform = None;
    }

    /// Runs `f` inside `catch_unwind`; on panic, drops the adapter, disables, and logs once.
    #[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
    pub fn run_guarded_with<R>(
        &mut self,
        ctx: &str,
        f: impl FnOnce() -> R,
        log: impl FnOnce(String),
    ) -> Option<R> {
        match catch_unwind(AssertUnwindSafe(f)) {
            Ok(v) => Some(v),
            Err(p) => {
                self.adapter = None;
                self.active = false;
                self.disabled = true;
                if !std::mem::replace(&mut self.logged_once, true) {
                    let why = p
                        .downcast_ref::<&str>()
                        .copied()
                        .or_else(|| p.downcast_ref::<String>().map(String::as_str))
                        .unwrap_or("unknown panic");
                    log(format!(
                        "screen reader disabled ({ctx} on {}): {why}",
                        std::env::consts::OS
                    ));
                }
                None
            }
        }
    }

    #[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
    pub fn attach<T: From<accesskit_winit::Event> + Send + 'static>(
        &mut self,
        el: &ActiveEventLoop,
        window: &Window,
        proxy: EventLoopProxy<T>,
    ) {
        if self.disabled {
            return;
        }
        self.adapter = self.run_guarded_with(
            "init",
            || accesskit_winit::Adapter::with_event_loop_proxy(el, window, proxy),
            |m| log_error(&m),
        );
    }

    #[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
    pub fn process_event(&mut self, window: &Window, event: &WindowEvent) {
        if self.disabled {
            return;
        }
        let Some(mut adapter) = self.adapter.take() else {
            return;
        };
        self.adapter = self.run_guarded_with(
            "process_event",
            || {
                adapter.process_event(window, event);
                adapter
            },
            |m| log_error(&m),
        );
    }

    /// Invokes `build` only while active, and pushes an update only when the tree or transform changed.
    #[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
    pub fn update_if_active(&mut self, build: impl FnOnce() -> (A11yTree, BoundsTransform)) {
        if !self.active || self.disabled || self.adapter.is_none() {
            return;
        }
        let (tree, xform) = build();
        if self.last_tree.as_ref() == Some(&tree) && self.last_xform == Some(xform) {
            return;
        }
        let Some(mut adapter) = self.adapter.take() else {
            return;
        };
        let update = to_tree_update(&tree, xform);
        self.adapter = self.run_guarded_with(
            "update",
            || {
                adapter.update_if_active(|| update);
                adapter
            },
            |m| log_error(&m),
        );
        if self.adapter.is_some() {
            self.last_tree = Some(tree);
            self.last_xform = Some(xform);
        }
    }
}
