//! The windowed `linterna online`: the keyboard drives this member's own slot (rule 11), the title shows the room
//! code and then the match's figures, and the speculative state is drawn each frame. Game sounds play once their
//! events are confirmed.

use audio::{AudioBackend, AudioPlayer};
use game::d3::{DrawList3d, PointerMode3d};
use game::{DrawList, Game};
use netplay::online::{OnlineMatch, OnlinePhase};
use netplay::{NetStatus, SlotInput, local_slots};
use render::compose::GameFrame;
use runtime::game_keys::GameKeys;
use runtime::gfx::Gfx;
use runtime::input_state::OnlinePointer;
use runtime::plans::{Plans, play_frame_audio};
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{DeviceEvent, DeviceId, ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::PhysicalKey;
use winit::window::{CursorGrabMode, Window, WindowId};

/// This member's slot inputs from the keyboard: W/S (and A/D, Space, Shift) or the arrows (and Enter), whichever
/// are held, all drive the one slot this member owns.
pub fn online_inputs(keys: &GameKeys, owned_mask: u8) -> Vec<SlotInput> {
    let mut inputs = keys.inputs();
    let [p1, p2] = [inputs.players[0], inputs.players[1]];
    for axis in 0..2 {
        if p1.axis[axis] == 0 {
            inputs.players[0].axis[axis] = p2.axis[axis];
        }
    }
    inputs.players[0].buttons |= p2.buttons;
    inputs.players[1] = Default::default();
    local_slots(&inputs, owned_mask)
        .into_iter()
        .flatten()
        .collect()
}

/// The window title for `phase`: the code to read out while waiting, then tick, round trip and delay.
pub fn online_title(
    game: &str,
    phase: &OnlinePhase,
    tick: Option<u32>,
    status: Option<&NetStatus>,
) -> String {
    match phase {
        OnlinePhase::Connecting => format!("{game} online: connecting"),
        OnlinePhase::Waiting { code } => {
            let (a, b) = code.split_at(code.len().min(3));
            format!("{game} online: code {a}-{b}, waiting for the other player")
        }
        OnlinePhase::Playing => {
            let rtt = status
                .and_then(|s| s.links.values().find_map(|l| l.rtt_ms))
                .map_or("-".to_string(), |ms| format!("{ms} ms"));
            let delay = status.and_then(|s| s.input_delay).unwrap_or(0);
            let tick = tick.unwrap_or(0);
            format!("{game} online: tick {tick}, round trip {rtt}, delay {delay}")
        }
        OnlinePhase::Ended(why) => format!("{game} online: ended ({why})"),
    }
}

/// The current title of `m`.
pub fn title_of<G: Game>(m: &OnlineMatch<G>) -> String {
    let status = m.status();
    online_title(
        G::NAME,
        m.phase(),
        m.ticks().map(|(t, _)| t),
        status.as_ref(),
    )
}

/// Frames between title updates.
const TITLE_EVERY: u64 = 15;

#[derive(Default)]
pub struct OnlineFrameBuf {
    lists: [DrawList; 2],
    lists_3d: [DrawList3d; 2],
    plans: Option<Plans>,
    drawn: Option<u32>,
}

impl OnlineFrameBuf {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn frame<'a, G: Game>(&'a mut self, state: &G::State, tick: u32) -> GameFrame<'a> {
        if self.drawn != Some(tick) {
            self.drawn = Some(tick);
            self.lists.swap(0, 1);
            self.lists[1].clear();
            G::draw(state, &mut self.lists[1]);
            self.lists_3d.swap(0, 1);
            self.lists_3d[1].clear();
            G::draw_3d(state, &mut self.lists_3d[1]);
            match self.plans.as_mut() {
                Some(plans) => plans.advance::<G>(state),
                None => self.plans = Some(Plans::new::<G>(state)),
            }
        }
        self.plans
            .as_ref()
            .expect("plans initialized")
            .frame_3d::<G>(
                state,
                [&self.lists[0], &self.lists[1]],
                [&self.lists_3d[0], &self.lists_3d[1]],
                tick,
                1.0,
            )
    }
}

pub(crate) type OnlineAudioPlayer = AudioPlayer<Box<dyn AudioBackend>>;

struct OnlineWindow<G: Game> {
    m: OnlineMatch<G>,
    audio: Option<OnlineAudioPlayer>,
    window: Option<Arc<Window>>,
    gfx: Option<Gfx>,
    keys: GameKeys,
    pointer: OnlinePointer,
    frames_buf: OnlineFrameBuf,
    started: Instant,
    last: Instant,
    frames: u64,
    desync_written: bool,
    error: Option<anyhow::Error>,
}

impl<G: Game> OnlineWindow<G> {
    fn sync_cursor_grab(&mut self) {
        let locked = self.pointer.focused
            && self.m.state().and_then(G::pointer_3d) == Some(PointerMode3d::LockedLook);
        if locked == self.pointer.cursor_locked {
            return;
        }
        self.pointer.cursor_locked = locked;
        if let Some(w) = self.window.as_ref() {
            if locked {
                if w.set_cursor_grab(CursorGrabMode::Locked).is_err() {
                    let _ = w.set_cursor_grab(CursorGrabMode::Confined);
                }
                w.set_cursor_visible(false);
            } else {
                let _ = w.set_cursor_grab(CursorGrabMode::None);
                w.set_cursor_visible(true);
            }
        }
    }

    fn frame(&mut self) -> anyhow::Result<()> {
        let now = Instant::now();
        let elapsed = u64::try_from((now - self.last).as_nanos()).unwrap_or(u64::MAX);
        self.last = now;
        let now_ms = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.sync_cursor_grab();
        let (keys, mask, locked) = (self.keys, self.m.owned_mask(), self.pointer.cursor_locked);
        let size = self.gfx.as_ref().map_or([1280, 720], |g| g.size);
        let ptr = &self.pointer;
        self.m.frame(now_ms, elapsed, &mut |state: &G::State| {
            let mut out = online_inputs(&keys, mask);
            if let Some(mouse) = ptr.mouse_for(G::pointer_3d(state), locked, size)
                && let Some(first) = out.first_mut()
            {
                first.pointer = Some(mouse);
            }
            out
        });
        let events = self.m.take_confirmed_events();
        self.frames += 1;
        if let Some(w) = self.window.as_ref()
            && (self.frames % TITLE_EVERY == 1 || matches!(self.m.phase(), OnlinePhase::Ended(_)))
        {
            w.set_title(&title_of(&self.m));
        }
        if !self.desync_written
            && let Some(report) = self.m.desync_report()
        {
            self.desync_written = true;
            std::fs::write("desync.json", serde_json::to_vec_pretty(report)?)?;
            eprintln!("wrote desync.json");
        }
        let (Some(state), Some(gfx)) = (self.m.state(), self.gfx.as_mut()) else {
            return Ok(());
        };
        let tick = self.m.ticks().map_or(0, |(t, _)| t);
        let frame = self.frames_buf.frame::<G>(state, tick);
        if let Some(audio) = &mut self.audio {
            let batches = events.iter().map(|batch| {
                (
                    batch.events.as_slice(),
                    &batch.positions,
                    &batch.positions_3d,
                )
            });
            play_frame_audio(audio, &frame, size, batches);
        }
        gfx.present_game(&frame)?;
        Ok(())
    }
}

impl<G: Game> ApplicationHandler for OnlineWindow<G> {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.gfx.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title(title_of(&self.m))
            .with_inner_size(LogicalSize::new(1280.0, 720.0));
        let made = el
            .create_window(attrs)
            .map_err(anyhow::Error::from)
            .and_then(|w| {
                let w = Arc::new(w);
                self.window = Some(Arc::clone(&w));
                Gfx::new(w, false)
            });
        match made {
            Ok(g) => self.gfx = Some(g),
            Err(e) => {
                self.error = Some(e);
                el.exit();
            }
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                self.m.leave();
                el.exit();
            }
            WindowEvent::Resized(s) => {
                if let Some(g) = self.gfx.as_mut() {
                    g.resize([s.width, s.height]);
                }
            }
            WindowEvent::Focused(focused) => {
                self.pointer.focused = focused;
                if !focused {
                    self.keys.clear();
                    self.pointer.buttons = 0;
                }
                self.sync_cursor_grab();
            }
            WindowEvent::CursorLeft { .. } => self.pointer.cursor_px = None,
            WindowEvent::CursorMoved { position, .. } => {
                self.pointer.cursor_px = Some([position.x as f32, position.y as f32]);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                self.pointer
                    .set_button(button, state == ElementState::Pressed);
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    self.keys.press(code, event.state == ElementState::Pressed);
                }
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _el: &ActiveEventLoop, _id: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta: (dx, dy) } = event
            && self.pointer.focused
            && self.pointer.cursor_locked
        {
            self.pointer.feed_delta(dx, dy);
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if let Err(e) = self.frame() {
            self.error = Some(e);
            el.exit();
        }
    }
}

/// Opens the window for a connected `m` and plays until it is closed.
pub fn run_window<G: Game>(m: OnlineMatch<G>) -> anyhow::Result<()> {
    run_window_with_audio(m, None)
}

pub(crate) fn run_window_with_audio<G: Game>(
    m: OnlineMatch<G>,
    audio: Option<OnlineAudioPlayer>,
) -> anyhow::Result<()> {
    let now = Instant::now();
    let mut app = OnlineWindow {
        m,
        audio,
        window: None,
        gfx: None,
        keys: GameKeys::default(),
        pointer: OnlinePointer {
            focused: true,
            ..OnlinePointer::default()
        },
        frames_buf: OnlineFrameBuf::new(),
        started: now,
        last: now,
        frames: 0,
        desync_written: false,
        error: None,
    };
    let el = EventLoop::new()?;
    el.set_control_flow(ControlFlow::Poll);
    el.run_app(&mut app)?;
    app.error.map_or(Ok(()), Err)
}
