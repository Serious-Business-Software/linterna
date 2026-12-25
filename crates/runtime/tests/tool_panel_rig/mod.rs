//! What the tool panel's tests share: a scratch game whose config has a value for every kind of block, a folder of its own
//! for each test's files, and a panel open on them.
#![allow(dead_code)] // Each test file uses its own part of this.

use game::session::Session;
use game::{ConfigError, Game, Inputs, Space, StateHasher, TickCtx, View, WidgetId, WorldPos};
use runtime::config::{Common, ConfigWatch};
use runtime::input::{
    ActionMap, DefaultResolver, DeviceEvent as D, HostEvent, KeyCode, LiveInput, MouseButton,
    TextEvent, default_manifest,
};
use runtime::launch::{LiveSession, MemoryProfile, ScriptedClock};
use runtime::tool_panel::ToolPanel;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use tools::{PrefsWatch, Tool};

/// `(speed, jumps, ghost, mode)`: a raw Q16.16 speed, a count that may not be 7, a flag and "slow" or "fast". It moves by
/// its inputs, and with `TUNES` it takes a new config while it runs.
pub struct Bench<const TUNES: bool>;

pub type Config = (i32, u32, bool, String);

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct State {
    pub config: Config,
    pub at: i32,
}

impl<const TUNES: bool> Game for Bench<TUNES> {
    type Config = Config;
    type State = State;
    const NAME: &'static str = "bench";
    const TICK_RATE: u32 = 60;

    fn init(config: &Config, _: u32) -> Result<State, ConfigError> {
        if config.1 == 7 {
            let (field, problem) = ("jumps".into(), "7 is unlucky".into());
            return Err(ConfigError::Invalid { field, problem });
        }
        let config = config.clone();
        Ok(State { config, at: 0 })
    }

    fn retune(state: &mut State, config: &Config) -> bool {
        state.config = config.clone();
        TUNES
    }

    fn tick(state: &mut State, inputs: &Inputs, _: &mut TickCtx) {
        state.at += i32::from(inputs.players[0].axis[0]) * state.config.0;
    }

    fn hash(state: &State, h: &mut StateHasher) {
        h.write_i32(state.config.0);
        h.write_u32(state.config.1);
        h.write_i32(state.at);
    }
}

pub type Live<const TUNES: bool> = LiveSession<Bench<TUNES>, MemoryProfile, ScriptedClock>;
pub type Panel<const TUNES: bool> = ToolPanel<Bench<TUNES>>;

pub const SPEED: usize = 0;
pub const JUMPS: usize = 1;
pub const GHOST: usize = 2;
pub const MODE: usize = 3;

/// Speed 0.48 of 0.1 to 1, 3 jumps, no ghost, slow.
pub fn config() -> Value {
    json!([31457, 3, false, "slow"])
}

/// One block of each kind.
pub fn tool() -> Tool {
    let json = json!({"title": "Jump", "game": "bench", "blocks": [
        {"slider": "/0", "label": "Speed", "as": "fx_raw", "min": "0.1", "max": "1", "step": "0.01", "unit": "m/s"},
        {"number": "/1", "label": "Jumps", "as": "int", "min": "0", "max": "10", "step": "1"},
        {"toggle": "/2", "label": "Ghost"},
        {"choice": "/3", "label": "Mode", "options": ["slow", "fast"]}]});
    Tool::parse(&json.to_string()).unwrap()
}

/// A folder of its own for each call, with the config file in it, removed when dropped.
pub struct Files(pub PathBuf);

impl Files {
    pub fn new() -> Files {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("tool-panel-{}-{n}", std::process::id()));
        std::fs::create_dir_all(dir.join("tools")).unwrap();
        let files = Files(dir);
        files.write("config.json", &config().to_string());
        files
    }

    pub fn write(&self, name: &str, text: &str) {
        std::fs::write(self.0.join(name), text).unwrap();
    }

    pub fn config_text(&self) -> String {
        std::fs::read_to_string(self.0.join("config.json")).unwrap()
    }

    pub fn watch(&self) -> ConfigWatch {
        let config = Some(self.0.join("config.json"));
        let common = Common {
            config,
            ..Common::default()
        };
        ConfigWatch::new("null", common)
    }

    pub fn open<const TUNES: bool>(&self, live: &Live<TUNES>) -> Panel<TUNES> {
        self.open_tool(tool(), live).unwrap()
    }

    pub fn open_tool<const TUNES: bool>(
        &self,
        tool: Tool,
        live: &Live<TUNES>,
    ) -> Result<Panel<TUNES>, runtime::tool_panel::OpenError> {
        ToolPanel::open(tool, live, Some(&self.watch()), PrefsWatch::new(&self.0))
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn live<const TUNES: bool>() -> Live<TUNES> {
    let session = Session::from_json(config(), 5, 60).unwrap();
    Live::from_session(session, None, 60).unwrap()
}

/// The drawable, as large as the virtual screen, so a pixel is a virtual pixel.
pub const VIEWPORT: [u32; 2] = [1280, 720];
/// The panel is on the screen only, so any view does.
pub const VIEW: View = View {
    center: WorldPos {
        chunk: [0; 2],
        local: [game::Fx::ZERO; 2],
    },
    half_height: game::Fx::ONE,
};

pub fn device(event: D) -> HostEvent {
    HostEvent::Device(event)
}

pub fn at(px: [f32; 2]) -> HostEvent {
    device(D::Pointer(px))
}

pub fn left(down: bool) -> HostEvent {
    device(D::MouseButton(MouseButton::Left, down))
}

pub fn key(code: KeyCode, down: bool) -> HostEvent {
    device(D::Key(code, down))
}

/// A key pressed and let go, with the text it types, as the window reports it.
pub fn typed(code: KeyCode, text: &str) -> [HostEvent; 3] {
    let commit = HostEvent::Text(TextEvent::Commit(text.into()));
    [key(code, true), commit, key(code, false)]
}

/// The middle of widget `id`, which may be scrolled out of view.
pub fn middle<G: Game>(panel: &ToolPanel<G>, id: WidgetId) -> [f32; 2] {
    let (layout, _) = panel.host().layout(panel.tree(), &VIEW);
    let [x, y, w, h] = layout.rect(id).unwrap().to_px();
    [(x + w / 2) as f32, (y + h / 2) as f32]
}

/// Moves the pointer to `id` and clicks it.
pub fn click<G: Game>(panel: &ToolPanel<G>, id: WidgetId) -> Vec<HostEvent> {
    vec![at(middle(panel, id)), left(true), left(false)]
}

/// The game's side of the window: its live input, sampled once a frame.
pub struct Pad(pub LiveInput);

impl Pad {
    pub fn new() -> Pad {
        let map = ActionMap::from_profile(&default_manifest(), &Default::default());
        Pad(LiveInput::new(map.unwrap(), VIEWPORT))
    }

    pub fn frame(&mut self, events: &[HostEvent]) -> Inputs {
        self.0.ingest(events);
        let camera = render::present::Camera::follow(WorldPos::default(), 10.0, 16.0 / 9.0);
        self.0.sample(&DefaultResolver, &camera, Space::Screen)
    }
}

/// The time of frame `n` at 60 frames a second.
pub fn frame_time(n: u64) -> Duration {
    Duration::from_micros(n * 16_667)
}
