//! The windowed `linterna online`: the keyboard drives this member's own slot (rule 11), the title shows the room
//! code and then the match's figures, and the speculative state is drawn each frame. No game sounds online yet
//! (presenting events under rollback is `NetSession`'s job).

use game::{DrawList, Game};
use netplay::online::{OnlineMatch, OnlinePhase};
use netplay::{NetStatus, SlotInput, local_slots};
use runtime::game_keys::GameKeys;
use runtime::gfx::Gfx;
use runtime::plans::Plans;
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::PhysicalKey;
use winit::window::{Window, WindowId};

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

struct OnlineWindow<G: Game> {
    m: OnlineMatch<G>,
    window: Option<Arc<Window>>,
    gfx: Option<Gfx>,
    keys: GameKeys,
    lists: [DrawList; 2],
    plans: Option<Plans>,
    drawn: Option<u32>,
    started: Instant,
    last: Instant,
    frames: u64,
    desync_written: bool,
    error: Option<anyhow::Error>,
}

impl<G: Game> OnlineWindow<G> {
    fn frame(&mut self) -> anyhow::Result<()> {
        let now = Instant::now();
        let elapsed = u64::try_from((now - self.last).as_nanos()).unwrap_or(u64::MAX);
        self.last = now;
        let now_ms = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let (keys, mask) = (self.keys, self.m.owned_mask());
        self.m.frame(now_ms, elapsed, &mut |_: &G::State| {
            online_inputs(&keys, mask)
        });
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
            gfx.present_game(&frame)?;
        }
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
            WindowEvent::Focused(false) => self.keys.clear(),
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    self.keys.press(code, event.state == ElementState::Pressed);
                }
            }
            _ => {}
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
    let now = Instant::now();
    let mut app = OnlineWindow {
        m,
        window: None,
        gfx: None,
        keys: GameKeys::default(),
        lists: [DrawList::default(), DrawList::default()],
        plans: None,
        drawn: None,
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
