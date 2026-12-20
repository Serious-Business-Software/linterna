//! The browser's online loop: a winit app on the canvas holding an `OnlineMatch`, the keyboard driving this
//! member's own slot (rule 11), the speculative state drawn each frame, and the view `online_status` reports. No
//! game sounds online yet (presenting events under rollback is `NetSession`'s job).

use super::{BrowserLobby, OnlineAction, OnlineStart, online_inputs, set_view, view_of};
use crate::gfx::init_gfx;
use game::{DrawList, Game};
use netplay::online::{OnlineMatch, OnlineOptions};
use netplay::start::DelayPolicy;
use runtime::game_keys::GameKeys;
use runtime::gfx::Gfx;
use runtime::plans::Plans;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use wasm_bindgen::JsCast;
use web_time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::PhysicalKey;
use winit::platform::web::{EventLoopExtWebSys, WindowAttributesExtWebSys};
use winit::window::{Window, WindowId};

thread_local! {
    static STARTED: Cell<bool> = const { Cell::new(false) };
}

/// Starts the checked request `plan` in the canvas `canvas_id`.
pub(crate) fn start(canvas_id: &str, plan: OnlineStart) -> Result<(), String> {
    if STARTED.with(Cell::get) {
        return Err("online play has already started on this page (one game per page)".into());
    }
    let canvas = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(canvas_id))
        .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok())
        .ok_or_else(|| format!("no canvas with id {canvas_id:?}"))?;
    match plan.game.as_str() {
        #[cfg(feature = "pong")]
        "pong" => {
            let config =
                serde_json::to_value(pong::PongConfig::default()).map_err(|e| e.to_string())?;
            run::<pong::Pong>(canvas, &plan, config)
        }
        other => Err(format!(
            "{other} does not play online in this build (try: pong)"
        )),
    }
}

/// Unpredictable 64-bit values from `crypto.getRandomValues`, for the seed and the match id.
fn crypto_random() -> Result<Box<dyn FnMut() -> u64>, String> {
    let crypto = web_sys::window()
        .and_then(|w| w.crypto().ok())
        .ok_or("this browser has no crypto.getRandomValues")?;
    let draw = move || {
        let mut bytes = [0u8; 8];
        crypto
            .get_random_values_with_u8_array(&mut bytes)
            .map(|_| u64::from_le_bytes(bytes))
    };
    draw().map_err(|_| "crypto.getRandomValues failed".to_string())?;
    Ok(Box::new(move || draw().unwrap_or_default()))
}

fn run<G: Game + 'static>(
    canvas: web_sys::HtmlCanvasElement,
    plan: &OnlineStart,
    config: serde_json::Value,
) -> Result<(), String> {
    let mut random = crypto_random()?;
    let seed = random() as u32;
    let (name, delay) = (plan.name.clone(), DelayPolicy::Auto);
    let opts = OnlineOptions {
        name,
        config,
        seed,
        delay,
        random,
    };
    let mut lobby = BrowserLobby::new(&plan.lobby_url);
    let m = match &plan.action {
        OnlineAction::Host => OnlineMatch::<G>::host(&mut lobby, opts),
        OnlineAction::Join(code) => OnlineMatch::<G>::join(&mut lobby, code, opts),
    }?;
    let el = EventLoop::new().map_err(|e| format!("could not start the event loop: {e}"))?;
    STARTED.with(|s| s.set(true));
    set_view(view_of(&m));
    let now = Instant::now();
    el.spawn_app(OnlinePlayer {
        canvas,
        m,
        gfx: Rc::new(RefCell::new(None)),
        started: false,
        keys: GameKeys::default(),
        lists: [DrawList::default(), DrawList::default()],
        plans: None,
        drawn: None,
        epoch: now,
        last: now,
        desync_logged: false,
    });
    Ok(())
}

struct OnlinePlayer<G: Game> {
    canvas: web_sys::HtmlCanvasElement,
    m: OnlineMatch<G>,
    gfx: Rc<RefCell<Option<Gfx>>>,
    started: bool,
    keys: GameKeys,
    lists: [DrawList; 2],
    plans: Option<Plans>,
    drawn: Option<u32>,
    epoch: Instant,
    last: Instant,
    desync_logged: bool,
}

impl<G: Game> OnlinePlayer<G> {
    fn frame(&mut self) {
        let now = Instant::now();
        let elapsed = u64::try_from((now - self.last).as_nanos()).unwrap_or(u64::MAX);
        self.last = now;
        let now_ms = u64::try_from((now - self.epoch).as_millis()).unwrap_or(u64::MAX);
        let (keys, mask) = (self.keys, self.m.owned_mask());
        self.m.frame(now_ms, elapsed, &mut |_: &G::State| {
            online_inputs(&keys, mask)
        });
        set_view(view_of(&self.m));
        if !self.desync_logged
            && let Some(report) = self.m.desync_report()
        {
            self.desync_logged = true;
            let json = serde_json::to_string(report).unwrap_or_default();
            web_sys::console::error_1(&format!("online desync: {json}").into());
        }
        let mut slot = self.gfx.borrow_mut();
        let Some(gfx) = slot.as_mut() else {
            return;
        };
        if let Some(state) = self.m.state() {
            let tick = self.m.ticks().map_or(0, |(t, _)| t);
            if self.drawn != Some(tick) {
                self.drawn = Some(tick);
                self.lists.swap(0, 1);
                self.lists[1].clear();
                G::draw(state, &mut self.lists[1]);
                match self.plans.as_mut() {
                    Some(plans) => plans.advance::<G>(state),
                    None => self.plans = Some(Plans::new::<G>(state)),
                }
            }
            if let Some(plans) = self.plans.as_ref() {
                let frame = plans.frame::<G>(state, [&self.lists[0], &self.lists[1]], tick, 1.0);
                if let Err(e) = gfx.present_game(&frame) {
                    web_sys::console::error_1(&format!("drawing failed: {e:#}").into());
                }
            }
        }
        gfx.window.request_redraw();
    }
}

impl<G: Game> ApplicationHandler for OnlinePlayer<G> {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.started {
            return;
        }
        self.started = true;
        let attrs = Window::default_attributes()
            .with_canvas(Some(self.canvas.clone()))
            .with_prevent_default(true);
        let window = match el.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                let message = format!("could not create the window: {e}");
                return web_sys::console::error_1(&message.into());
            }
        };
        let slot = self.gfx.clone();
        wasm_bindgen_futures::spawn_local(async move {
            match init_gfx(window.clone(), G::shaders()).await {
                Ok(g) => {
                    *slot.borrow_mut() = Some(g);
                    window.request_redraw();
                }
                Err(e) => web_sys::console::error_1(&format!("{e:#}").into()),
            }
        });
    }

    fn window_event(&mut self, _el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::Resized(s) => {
                if let Some(g) = self.gfx.borrow_mut().as_mut() {
                    g.resize([s.width, s.height]);
                }
            }
            WindowEvent::RedrawRequested => self.frame(),
            WindowEvent::Focused(false) => self.keys.clear(),
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    self.keys.press(code, event.state == ElementState::Pressed);
                }
            }
            _ => {}
        }
    }
}
