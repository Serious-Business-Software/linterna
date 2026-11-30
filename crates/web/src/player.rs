//! The winit web event loop for one game: draws the game's draw list into the canvas.

use crate::gfx::init_gfx;
use app::game_cmd::{Common, session_at};
use app::gfx::Gfx;
use game::session::Session;
use game::{DrawList, Game};
use render::draw_list::{build_draw_list, camera_for_view};
use render::instance::SpriteInstance;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use wasm_bindgen::JsCast;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::platform::web::{EventLoopExtWebSys, WindowAttributesExtWebSys};
use winit::window::{Window, WindowId};

/// Shows the fallback message when the page has an element with this id.
const FALLBACK_ID: &str = "fallback";

fn show_fallback(message: &str) {
    web_sys::console::error_1(&message.into());
    let element = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(FALLBACK_ID));
    if let Some(e) = element {
        e.set_text_content(Some(message));
        let _ = e.remove_attribute("hidden");
    }
}

struct Player<G: Game> {
    canvas: web_sys::HtmlCanvasElement,
    session: Session<G>,
    gfx: Rc<RefCell<Option<Gfx>>>,
    started: bool,
    list: DrawList,
    instances: Vec<SpriteInstance>,
}

impl<G: Game> Player<G> {
    fn draw(&mut self) {
        let mut slot = self.gfx.borrow_mut();
        let Some(g) = slot.as_mut() else { return };
        if g.is_hidden() {
            return;
        }
        let camera = camera_for_view(&G::view(self.session.state()), g.aspect());
        build_draw_list(&self.list, &self.list, 1.0, &camera, &mut self.instances);
        if let Err(e) = g.present(&camera, &self.instances) {
            show_fallback(&format!("drawing failed: {e:#}"));
        }
        g.window.request_redraw();
    }
}

impl<G: Game> ApplicationHandler for Player<G> {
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
            Err(e) => return show_fallback(&format!("could not create the window: {e}")),
        };
        let slot = self.gfx.clone();
        wasm_bindgen_futures::spawn_local(async move {
            match init_gfx(window.clone()).await {
                Ok(g) => {
                    *slot.borrow_mut() = Some(g);
                    window.request_redraw();
                }
                Err(e) => show_fallback(&format!("{e:#}")),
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
            WindowEvent::RedrawRequested => self.draw(),
            _ => {}
        }
    }
}

fn run<G: Game + 'static>(
    canvas: web_sys::HtmlCanvasElement,
    default_config: &str,
    seed: u32,
) -> anyhow::Result<()> {
    let common = Common {
        seed,
        ..Common::default()
    };
    let session = session_at::<G>(default_config, &common, 0)?;
    let mut list = DrawList::default();
    G::draw(session.state(), &mut list);
    let player = Player {
        canvas,
        session,
        gfx: Rc::new(RefCell::new(None)),
        started: false,
        list,
        instances: Vec::new(),
    };
    let el = EventLoop::new()?;
    el.set_control_flow(ControlFlow::Wait);
    el.spawn_app(player);
    Ok(())
}

pub fn start(canvas_id: &str, game: &str, seed: u32) -> anyhow::Result<()> {
    let canvas = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(canvas_id))
        .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok())
        .ok_or_else(|| anyhow::anyhow!("no canvas with id {canvas_id:?}"))?;
    match game {
        "pong" => run::<pong::Pong>(canvas, include_str!("../../pong/pong.json"), seed),
        other => anyhow::bail!(
            "unknown game {other:?}; valid games: {}",
            crate::GAMES.join(", ")
        ),
    }
}
