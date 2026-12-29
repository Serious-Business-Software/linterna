//! The panel of an on-demand tool (contract `docs/superpowers/specs/2026-12-24-on-demand-tools-contract.md`): the tool's
//! controls beside the running game, with their own tree and `ui::Host`. Like `Rewind`, it has no window. Desktop only.

mod edits;
mod file;
mod input;
mod keys;
mod leave;
mod tree;

pub use edits::TRY_LIMIT;
pub use leave::Ask;
pub use tree::{
    APPLY, CANCEL, DISCARD, DONE, PANEL, PAUSE, REDO, RESTART, REVERT, SAVE_BEFORE, SCROLL, UNDO,
    answers, control, option, stepper,
};

use crate::config::{ConfigWatch, complete_config};
use crate::input::HostEvent;
use crate::launch::{HostClock, LiveSession, NoTools, ProfileStore};
use edits::Moving;
use game::{DrawItem, DrawList, Game, UiState, UiTree, View, WorldPos};
use input::Input;
use serde_json::Value;
use std::marker::PhantomData;
use std::path::PathBuf;
use std::time::Duration;
use tools::{History, PrefsWatch, Steps, Tool, ToolError};
use ui::{TextScale, Theme, ThemeWatch, UiEnv};

/// Whether this desktop build opens tools when a game requests them.
pub const AVAILABLE: bool = cfg!(any(debug_assertions, feature = "tuning-tools"));
/// The first draw id of the panel's items. No game UI, overlay, console, profiler, toast or rewind bar uses the block.
pub const DRAW_ID: u32 = 0x7f60_0000;
/// The layer of all of the panel's items.
pub const LAYER: i8 = i8::MAX;

/// Why a tool does not open.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum OpenError {
    #[error(transparent)]
    Refused(#[from] NoTools),
    #[error("the tool is for {0}, not for this game")]
    OtherGame(String),
    #[error(transparent)]
    Tool(#[from] ToolError),
    #[error("the config file: {0}")]
    ConfigFile(String),
}

/// What a frame of the panel leaves to its window.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PanelFrame {
    /// The frame's events as the game and its UI may see them (rule 22).
    pub events: Vec<HostEvent>,
    /// The game runs no tick this frame: it is paused, or its inputs are running again.
    pub hold: bool,
    /// The game took an edit into its state, so an open rewind bar closes.
    pub retuned: bool,
    /// What the window has to do, in this order.
    pub asks: Vec<Ask>,
}

/// How often the preferences and the theme are read again.
const POLL: Duration = Duration::from_millis(500);

/// An open tool.
pub struct ToolPanel<G: Game> {
    tool: Tool,
    /// Each slider's steps, kept because making them tries every one.
    steps: Vec<Option<Steps>>,
    /// The running config when the tool opened, completed, and each block's value now.
    base: Value,
    values: Vec<Value>,
    history: History,
    prefs: PrefsWatch,
    theme: Option<PathBuf>,
    host: ui::Host,
    state: UiState,
    tree: UiTree,
    /// What the game or the block said against a block's last value.
    refused: Vec<Option<String>>,
    /// What is wrong with the preferences and with the theme.
    wrong: [Option<String>; 2],
    /// What came of the last change, when that belongs to no block.
    says: Option<String>,
    moving: Option<Moving>,
    /// A try took too long, so the game gets a value only when its drag ends.
    slow: bool,
    retuned: bool,
    paused: bool,
    /// The panel asks about its unapplied edits, closes once they are applied, or lost its session to a loaded save.
    leaving: bool,
    closing: bool,
    replaced: bool,
    /// Done closed it, with nothing left unapplied.
    done: bool,
    asks: Vec<Ask>,
    input: Input,
    /// The time of the last frame, and when the preferences are read next.
    last: Option<Duration>,
    poll: Duration,
    _game: PhantomData<fn() -> G>,
}

impl<G: Game> ToolPanel<G> {
    /// Opens `tool` on the running game. `watch` is the window's config file, and `prefs` watches the preferences of the
    /// folder the tool is from.
    pub fn open<S: ProfileStore, C: HostClock>(
        tool: Tool,
        live: &LiveSession<G, S, C>,
        watch: Option<&ConfigWatch>,
        prefs: PrefsWatch,
    ) -> Result<ToolPanel<G>, OpenError> {
        if let Some(why) = live.no_tools(watch) {
            return Err(why.into());
        }
        if tool.game != G::NAME {
            return Err(OpenError::OtherGame(tool.game));
        }
        tool.check()?;
        let path = watch.and_then(ConfigWatch::path).unwrap_or("".as_ref());
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string());
        let file: Value = text
            .and_then(|text| serde_json::from_str(&text).map_err(|e| e.to_string()))
            .map_err(OpenError::ConfigFile)?;
        let env = UiEnv {
            reduce_motion: true,
            screen: G::SCREEN,
            ..UiEnv::headless()
        };
        let base = complete_config::<G>(live.config()).unwrap_or_default();
        let mut panel = ToolPanel {
            steps: tool.blocks.iter().map(|block| block.steps()).collect(),
            refused: vec![None; tool.blocks.len()],
            values: Vec::new(),
            history: History::new(&tool, &base, &file)?,
            tool,
            base,
            prefs,
            theme: None,
            host: ui::Host::new(Theme::default(), None, env, 60),
            state: UiState::default(),
            tree: UiTree::default(),
            wrong: [None, None],
            says: None,
            moving: None,
            slow: false,
            retuned: false,
            paused: false,
            leaving: false,
            closing: false,
            replaced: false,
            done: false,
            asks: Vec::new(),
            input: Input::default(),
            last: None,
            poll: Duration::ZERO,
            _game: PhantomData,
        };
        panel.read_prefs();
        panel.paused = panel.prefs.prefs().pause_on_open;
        panel.refresh(live);
        Ok(panel)
    }

    pub fn tool(&self) -> &Tool {
        &self.tool
    }

    pub fn history(&self) -> &History {
        &self.history
    }

    /// The panel's widgets as last shown.
    pub fn tree(&self) -> &UiTree {
        &self.tree
    }

    pub fn host(&self) -> &ui::Host {
        &self.host
    }

    /// Whether a number is being typed, so that the keyboard is the panel's.
    pub fn is_typing(&self) -> bool {
        self.host.editing()
    }

    /// For a window that has a key's text in the key's own frame: none of the next frame's is from a key of the last.
    pub(crate) fn text_is_new(&mut self) {
        self.input.early = false;
    }

    /// Whether the game runs no tick now: it is paused, or its inputs are running again.
    pub fn holds<S: ProfileStore, C: HostClock>(&self, live: &LiveSession<G, S, C>) -> bool {
        self.paused || live.rerun().is_some()
    }

    /// Whether the game took an edit since this or the last frame's [`PanelFrame::retuned`] was read.
    pub(crate) fn take_retuned(&mut self) -> bool {
        std::mem::take(&mut self.retuned)
    }

    /// Takes a frame's host events and puts finished edits into effect, before the frame's ticks and once the events of
    /// the last tick are read. `now` is a clock that only goes forward. The window asks [`LiveSession::take_cycled`]
    /// after it: a re-run or a restart may have put another session in the live one's place.
    pub fn frame<S: ProfileStore, C: HostClock>(
        &mut self,
        live: &mut LiveSession<G, S, C>,
        events: &[HostEvent],
        viewport: [u32; 2],
        mut now: impl FnMut() -> Duration,
    ) -> PanelFrame {
        let time = now();
        let passed = time.saturating_sub(self.last.replace(time).unwrap_or(time));
        if time >= self.poll {
            self.read_prefs();
            self.poll = time + POLL;
        }
        self.refresh(live);
        self.input.feed.set_viewport(viewport);
        let mut game = Vec::new();
        for event in events {
            if self.route(event, &mut game) {
                self.resolve(live, &mut game);
            }
        }
        self.resolve(live, &mut game);
        self.try_moving(live, &mut now);
        live.advance_rerun(now);
        self.refresh(live);
        self.host.advance(&self.tree, passed.as_millis() as u32);
        PanelFrame {
            events: game,
            hold: self.holds(live),
            retuned: self.take_retuned(),
            asks: std::mem::take(&mut self.asks),
        }
    }

    /// Reads the preferences and the theme again (rule 24a). What is wrong with them shows in the panel, and the last
    /// good ones stay.
    fn read_prefs(&mut self) {
        if let Some(read) = self.prefs.poll() {
            self.wrong[0] = read.err().map(|e| format!("prefs.json: {e}"));
        }
        let theme = self.prefs.theme();
        if theme != self.theme {
            let host = ui::Host::new(Theme::default(), None, self.host.env.clone(), 60);
            (self.host, self.wrong[1]) = match &theme {
                Some(path) => {
                    let (watch, error) = ThemeWatch::new(path, None);
                    let missing = || {
                        (!path.is_file()).then(|| {
                            format!(
                                "no theme file {}",
                                self.prefs.prefs().theme.as_deref().unwrap_or_default()
                            )
                        })
                    };
                    let error = error.map(|e| e.to_string()).or_else(missing);
                    (host.watching(watch), error)
                }
                None => (host, None),
            };
            self.theme = theme;
        } else if let Some(read) = self.host.poll_theme() {
            self.wrong[1] = read.err().map(|e| e.to_string());
        }
        self.host.env.text_scale = match self.prefs.prefs().text_scale {
            125 => TextScale::P125,
            150 => TextScale::P150,
            200 => TextScale::P200,
            _ => TextScale::P100,
        };
    }

    /// Takes the blocks' values from the history and the control being moved, and declares the widgets again.
    fn refresh<S: ProfileStore, C: HostClock>(&mut self, live: &LiveSession<G, S, C>) {
        let config = self.history.config(&self.base).unwrap_or_default();
        let value = |block: &tools::Block| config.pointer(block.pointer()).cloned();
        let values = self.tool.blocks.iter().map(value);
        self.values = values.map(Option::unwrap_or_default).collect();
        if let Some(moving) = &self.moving {
            self.values[moving.block] = moving.value.clone();
        }
        self.tree = self.declare(live);
    }

    /// Appends the panel to `out`, a copy of the frame's list, after everything else (rule 22). Never into a capture.
    pub fn draw(&mut self, out: &mut DrawList) {
        let mut own = DrawList::default();
        self.host.draw(&self.tree, &CAMERA, &mut own);
        let layer = |item: &DrawItem| match item {
            DrawItem::Fill { layer, .. } | DrawItem::Text { layer, .. } => *layer,
            _ => 0,
        };
        let mut order: Vec<usize> = (0..own.items().len()).collect();
        order.sort_by_key(|&i| layer(&own.items()[i].2));
        for (id, i) in (DRAW_ID..).zip(order) {
            let mut item = own.items()[i].2.clone();
            if let DrawItem::Fill { layer, .. } | DrawItem::Text { layer, .. } = &mut item {
                *layer = LAYER;
            }
            match own.clip(i) {
                Some(clip) => out.push_clipped(id, true, item, clip),
                None => out.push_in(own.space(i), id, true, item),
            }
        }
    }
}

/// The panel is placed on the screen only, so any view does.
const CAMERA: View = View {
    center: WorldPos {
        chunk: [0; 2],
        local: [fixed::Fx::ZERO; 2],
    },
    half_height: fixed::Fx::ONE,
};
