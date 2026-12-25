//! What a window does with on-demand tools (contract `docs/superpowers/specs/2026-12-24-on-demand-tools-contract.md`,
//! rules 9, 17, 18 and 20 to 24). Like `Rewind`, it has no window itself. Desktop only.

mod held;
mod leave;
mod list;
pub mod mail;

pub use held::Held;
pub use list::{Pick, ToolList};

use crate::config::ConfigWatch;
use crate::input::{DeviceEvent as D, HostEvent, KeyCode};
use crate::launch::{HostClock, LiveSession, ProfileStore};
use crate::tool_panel::ToolPanel;
use game::{Game, ScreenSetup};
use leave::{Next, Offer};
use mail::{Letter, Mail, Post};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tools::{Asked, Report, Want};

/// Opens and closes a tool, and with Shift gives it the keyboard and takes it back (rule 23).
pub const TOOLS_KEY: KeyCode = KeyCode::F7;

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

/// The open tool, its name, and what was last reported of it.
struct Open<G: Game> {
    name: String,
    panel: ToolPanel<G>,
    told: Option<Report>,
}

/// The tools of one window: at most one open, or the list of them.
pub struct ToolWindow<G: Game> {
    dir: PathBuf,
    mail: Mail,
    open: Option<Open<G>>,
    list: Option<ToolList>,
    /// The tool F7 opens.
    last: Option<String>,
    /// What waits for the panel's question to be answered.
    next: Option<Next>,
    /// F7 presses since the last frame, each with whether Shift was down, and whether Shift is.
    keys: Vec<bool>,
    shift: bool,
    /// Escape, where no tool takes it, closes the window.
    escape_quits: bool,
    /// The window's close button, or that Escape, was pressed.
    quit: bool,
    /// The console opened, and gets the releases of what is held.
    let_go: bool,
    /// The number of the last [`Post::Load`] or [`Post::List`], and whether its letter is still wanted.
    asked: (u32, bool),
    /// A closed tool's [`LiveSession::before_edits`] goes once nothing runs again.
    forget: bool,
    held: Held,
    setup: ScreenSetup,
    viewport: [u32; 2],
    pointer: Option<[f32; 2]>,
    down: Vec<KeyCode>,
    frame: WindowFrame,
}

/// The runner has a frame's text before its keys. The panel tells by a key whose its text is, so the key goes first,
/// unless a number is being typed and all of it is the panel's.
fn text_after_keys(events: &mut Vec<HostEvent>) {
    let key = |event: &HostEvent| matches!(event, HostEvent::Device(D::Key(_, true)));
    if let Some(last) = events.iter().rposition(key) {
        let rest = events.split_off(last + 1);
        let text = |event: &HostEvent| matches!(event, HostEvent::Text(_));
        let (text, keys): (Vec<_>, Vec<_>) = events.drain(..).partition(text);
        events.extend(keys.into_iter().chain(text).chain(rest));
    }
}

impl<G: Game> ToolWindow<G> {
    /// The tools in `dir`, with `mail` from [`mail::start`].
    pub fn new(dir: &Path, mail: Mail) -> ToolWindow<G> {
        ToolWindow {
            dir: dir.into(),
            mail,
            open: None,
            list: None,
            last: None,
            next: None,
            keys: Vec::new(),
            shift: false,
            escape_quits: false,
            quit: false,
            let_go: false,
            asked: (0, false),
            forget: false,
            held: Held::default(),
            setup: ScreenSetup {
                screen: G::SCREEN,
                ..ScreenSetup::default()
            },
            viewport: [0; 2],
            pointer: None,
            down: Vec::new(),
            frame: WindowFrame::default(),
        }
    }

    /// The open tool.
    pub fn panel(&self) -> Option<&ToolPanel<G>> {
        self.open.as_ref().map(|open| &open.panel)
    }

    pub fn list(&self) -> Option<&ToolList> {
        self.list.as_ref()
    }

    /// Whether a tool or the list is up. A locked pointer is then released, and the window leaves Escape to
    /// [`ToolWindow::frame`], which sees whether it was meant for them.
    pub fn is_open(&self) -> bool {
        self.open.is_some() || self.list.is_some()
    }

    /// Whether key presses are for the tools, so that no other key of the engine takes them.
    pub fn has_keys(&self) -> bool {
        let panel = self.panel();
        self.list.is_some() || panel.is_some_and(|panel| panel.has_keys() || panel.is_typing())
    }

    /// Whether Escape would now close the window, as no text of the game's is being typed.
    pub fn set_escape_quits(&mut self, quits: bool) {
        self.escape_quits = quits;
    }

    /// Lets go of all that is held, as the console has opened and takes its release.
    pub fn let_go(&mut self) {
        self.let_go = true;
    }

    /// Whether Shift is held, from the window's modifier state.
    pub fn set_shift(&mut self, held: bool) {
        self.shift = held;
    }

    /// Takes F7, once the console has not; `true` when the key was the tools'. It acts with the next frame, after what
    /// was pressed before it.
    pub fn handle_key(&mut self, key: KeyCode, down: bool, repeat: bool) -> bool {
        let mine = G::TOOLS_KEY && key == TOOLS_KEY;
        if mine && down && !repeat {
            self.keys.push(self.shift);
        }
        mine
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
        let lost = HostEvent::Device(D::Focus(false));
        let mut seen = events.to_vec();
        let let_go = std::mem::take(&mut self.let_go);
        if let_go {
            seen.push(lost.clone());
        }
        self.track(&seen, viewport);
        if let Some(list) = &mut self.list {
            let (events, pick) = list.route(seen, viewport);
            seen = events;
            if let Some(pick) = pick {
                self.list = None;
                if let Pick::Open(name) = pick {
                    self.load(name);
                }
            }
        } else if let Some(open) = &mut self.open {
            open.panel.text_is_new();
            let typing = open.panel.is_typing();
            if !typing {
                text_after_keys(&mut seen);
            }
            let frame = open.panel.frame(live, &seen, viewport, &mut now);
            seen = frame.events;
            if !typing {
                seen.sort_by_key(|event| !matches!(event, HostEvent::Text(_)));
            }
            self.frame.retuned |= frame.retuned;
            self.does(live, watch.as_deref_mut(), frame.asks);
        }
        if self.open.is_none() {
            // What Discard began goes on without the panel.
            live.advance_rerun(&mut now);
        }
        if let_go && let Some(i) = seen.iter().rposition(|event| *event == lost) {
            seen.remove(i);
        }
        let escape = HostEvent::Device(D::Key(KeyCode::Escape, true));
        if self.escape_quits && seen.contains(&escape) {
            seen.retain(|event| *event != escape);
            self.quit = true;
        }
        let watch = watch.as_deref();
        if std::mem::take(&mut self.quit) {
            self.want(live, watch, Next::Quit);
        }
        for shift in std::mem::take(&mut self.keys) {
            self.pressed(live, watch, shift);
        }
        if self.next.is_none()
            && let Some(letter) = self.mail.take()
        {
            self.read(live, watch, letter);
        }
        self.tell();
        if live.rerun().is_none() && std::mem::take(&mut self.forget) {
            live.forget_before_edits();
        }
        let holds = self.panel().is_some_and(|panel| panel.holds(live));
        self.frame.hold = holds || live.rerun().is_some();
        self.frame.events = self.held.pass(seen, self.frame.hold);
        if let_go {
            self.held = Held::default();
        }
        std::mem::take(&mut self.frame)
    }

    /// Where the pointer is and which keys are down, for a panel that opens under them.
    fn track(&mut self, events: &[HostEvent], viewport: [u32; 2]) {
        self.viewport = viewport;
        for event in events {
            match event {
                HostEvent::Device(D::Pointer(px)) => self.pointer = Some(*px),
                HostEvent::Device(D::PointerLeft) => self.pointer = None,
                HostEvent::Device(D::Key(key, down)) => {
                    self.down.retain(|k| k != key);
                    self.down.extend(down.then_some(*key));
                }
                HostEvent::Device(D::Focus(false)) => self.down.clear(),
                _ => {}
            }
        }
    }

    fn pressed<S: ProfileStore, C: HostClock>(
        &mut self,
        live: &mut LiveSession<G, S, C>,
        watch: Option<&ConfigWatch>,
        shift: bool,
    ) {
        match (&mut self.open, shift) {
            (Some(open), true) => open.panel.take_keys(!open.panel.has_keys()),
            (None, true) => {}
            (Some(_), false) => self.want(live, watch, Next::Close { asked: false }),
            // A second press takes back the first.
            (None, false) if self.list.take().is_some() || self.asked.1 => self.asked.1 = false,
            (None, false) => match self.last.clone() {
                Some(name) => self.load(name),
                None => self.ask(Post::List),
            },
        }
    }

    fn load(&mut self, name: String) {
        self.ask(|n| Post::Load(n, name));
    }

    fn ask(&mut self, post: impl FnOnce(u32) -> Post) {
        self.asked = (self.asked.0.wrapping_add(1), true);
        self.mail.post(post(self.asked.0));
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
        let offer = |name, tool, asked| Offer { name, tool, asked };
        match letter {
            Letter::Asked(Asked { tool, want }) => match want {
                Want::Open(new) => self.offer(live, watch, offer(tool, new, true)),
                Want::Close if self.open.as_ref().is_some_and(|open| open.name == tool) => {
                    self.want(live, watch, Next::Close { asked: true });
                }
                Want::Close => self.mail.post(Post::Answer(None)),
            },
            Letter::Loaded(n, ..) | Letter::Listed(n, _) if self.asked != (n, true) => {}
            Letter::Loaded(_, name, tool) => {
                self.asked.1 = false;
                match tool {
                    Ok(tool) => self.offer(live, watch, offer(name, tool, false)),
                    Err(why) => {
                        // It may have been deleted, so the next F7 shows what there is.
                        self.last = None;
                        self.note("Tool not opened", why);
                    }
                }
            }
            Letter::Listed(_, list) => {
                self.asked.1 = false;
                match list {
                    Err(why) => self.note("No tools", why),
                    Ok(list) if list.is_empty() => {
                        let why = format!("{} has no saved tools. Ask an agent for one.", G::NAME);
                        self.note("No tools", why);
                    }
                    Ok(list) => {
                        let list = ToolList::new(list, self.setup, self.viewport, self.pointer);
                        self.list = Some(list);
                    }
                }
            }
        }
    }
}
