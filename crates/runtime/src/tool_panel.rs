//! The panel of an on-demand tool (contract `docs/superpowers/specs/2026-12-24-on-demand-tools-contract.md`): the tool's
//! controls beside the running game, with their own tree and `ui::Host`. Like `Rewind`, it has no window. Desktop only.

mod tree;

pub use tree::{PANEL, SCROLL, control, option, stepper};

use crate::config::{ConfigWatch, complete_config};
use crate::launch::{HostClock, LiveSession, NoTools, ProfileStore};
use game::{Game, UiState, UiTree};
use serde_json::Value;
use std::marker::PhantomData;
use tools::{History, PrefsWatch, Steps, Tool, ToolError};
use ui::{Theme, UiEnv};

/// Whether windows open tools in this build (rule 24): debug builds do.
pub const AVAILABLE: bool = cfg!(debug_assertions);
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
    host: ui::Host,
    state: UiState,
    tree: UiTree,
    /// What the game or the block said against a block's last value.
    refused: Vec<Option<String>>,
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
            host: ui::Host::new(Theme::default(), None, env, 60),
            state: UiState::default(),
            tree: UiTree::default(),
            _game: PhantomData,
        };
        panel.refresh();
        Ok(panel)
    }

    /// The panel's widgets as last shown.
    pub fn tree(&self) -> &UiTree {
        &self.tree
    }

    pub fn host(&self) -> &ui::Host {
        &self.host
    }

    /// Takes the blocks' values from the history, and declares the widgets again.
    fn refresh(&mut self) {
        let config = self.history.config(&self.base).unwrap_or_default();
        let value = |block: &tools::Block| config.pointer(block.pointer()).cloned();
        let values = self.tool.blocks.iter().map(value);
        self.values = values.map(Option::unwrap_or_default).collect();
        self.tree = self.declare();
    }
}
