//! What a window does with on-demand tools (contract `docs/superpowers/specs/2026-12-24-on-demand-tools-contract.md`,
//! rules 9, 17, 18 and 20 to 24). Like `Rewind`, it has no window itself. Desktop only.

mod held;
mod leave;
mod list;
pub mod mail;

pub use held::Held;
pub use list::{Pick, ToolList};

use crate::config::ConfigWatch;
use crate::input::HostEvent;
use crate::launch::{HostClock, LiveSession, ProfileStore};
use crate::tool_panel::ToolPanel;
use game::{Game, ScreenSetup};
use leave::{Next, Offer};
use mail::{Letter, Mail, Post};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tools::{Asked, Want};

/// What a frame of the tools leaves to their window.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WindowFrame {
    /// The frame's events as the game and its UI may see them.
    pub events: Vec<HostEvent>,
    /// The game runs no tick this frame.
    pub hold: bool,
    /// The game took an edit into its state, so an open rewind bar closes.
    pub retuned: bool,
    /// The window closes: no edit is left to lose.
    pub quit: bool,
    /// Toasts, each a title and a line.
    pub notes: Vec<[String; 2]>,
}

/// The open tool and its name.
struct Open<G: Game> {
    name: String,
    panel: ToolPanel<G>,
}

/// The tools of one window: at most one open, or the list of them.
pub struct ToolWindow<G: Game> {
    dir: PathBuf,
    mail: Mail,
    open: Option<Open<G>>,
    /// What waits for the panel's question to be answered.
    next: Option<Next>,
    setup: ScreenSetup,
    viewport: [u32; 2],
    frame: WindowFrame,
}

impl<G: Game> ToolWindow<G> {
    /// The tools in `dir`, with `mail` from [`mail::start`].
    pub fn new(dir: &Path, mail: Mail) -> ToolWindow<G> {
        ToolWindow {
            dir: dir.into(),
            mail,
            open: None,
            next: None,
            setup: ScreenSetup {
                screen: G::SCREEN,
                ..ScreenSetup::default()
            },
            viewport: [0; 2],
            frame: WindowFrame::default(),
        }
    }

    /// The open tool.
    pub fn panel(&self) -> Option<&ToolPanel<G>> {
        self.open.as_ref().map(|open| &open.panel)
    }

    /// One frame, before its ticks: takes the frame's `events`, and does what they and the agent ask for. `watch` is the
    /// window's config file. The window asks [`LiveSession::take_cycled`] after it.
    pub fn frame<S: ProfileStore, C: HostClock>(
        &mut self,
        live: &mut LiveSession<G, S, C>,
        mut watch: Option<&mut ConfigWatch>,
        events: &[HostEvent],
        viewport: [u32; 2],
        mut now: impl FnMut() -> Duration,
    ) -> WindowFrame {
        self.viewport = viewport;
        let mut seen = events.to_vec();
        if let Some(open) = &mut self.open {
            let frame = open.panel.frame(live, events, viewport, &mut now);
            seen = frame.events;
            self.frame.retuned |= frame.retuned;
            self.does(live, watch.as_deref_mut(), frame.asks);
        } else {
            // What Discard began goes on without the panel.
            live.advance_rerun(&mut now);
        }
        let watch = watch.as_deref();
        if self.next.is_none()
            && let Some(letter) = self.mail.take()
        {
            self.read(live, watch, letter);
        }
        let holds = self.panel().is_some_and(|panel| panel.holds(live));
        self.frame.hold = holds || live.rerun().is_some();
        self.frame.events = seen;
        std::mem::take(&mut self.frame)
    }

    fn note(&mut self, title: &str, line: String) {
        self.frame.notes.push([title.into(), line]);
    }

    fn read<S: ProfileStore, C: HostClock>(
        &mut self,
        live: &mut LiveSession<G, S, C>,
        watch: Option<&ConfigWatch>,
        letter: Letter,
    ) {
        match letter {
            Letter::Asked(Asked { tool, want }) => match want {
                Want::Open(new) => self.offer(
                    live,
                    watch,
                    Offer {
                        name: tool,
                        tool: new,
                        asked: true,
                    },
                ),
                Want::Close if self.open.as_ref().is_some_and(|open| open.name == tool) => {
                    self.want(live, watch, Next::Close { asked: true });
                }
                Want::Close => self.mail.post(Post::Answer(None)),
            },
            Letter::Loaded(..) | Letter::Listed(..) => {}
        }
    }
}
