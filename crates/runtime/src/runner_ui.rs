//! A runner's UI (UI contract, Fixed rules 10, 17 and 18): the feed of host events and the `ui::Host`, shared by the
//! desktop window and the web player so both resolve and draw a game's widgets the same way.

use crate::input::{Capture, HostEvent};
use crate::ui_feed::UiFeed;
use game::{DrawList, Game, Inputs, UiTree, WidgetId};
use std::collections::{BTreeMap, BTreeSet};
use ui::a11y::{A11yAction, A11yNode, A11yTree, AnnouncementSpec, LiveEntry};

/// A runner's UI: the feed and the host, with the tree of the state last drawn. Both runners keep one and call
/// `ingest` once a frame after `LiveInput` has read the frame's events, `tick` on each due tick's live sample, and
/// `frame` then `draw` once a frame. A game without widgets costs one empty tree a tick and a frame.
pub struct RunnerUi {
    feed: UiFeed,
    host: ui::Host,
    tree: UiTree,
    /// Whether the input is captured for a text field being edited.
    capture: bool,
    /// True after `clear_pointer` until the next frame's `ingest` so ticks do not re-hover widgets.
    pointer_suppressed: bool,
    /// Presentation-only tab child cursor so screen-reader focus can sit on an unselected tab.
    tab_focus: Option<(WidgetId, u16)>,
    /// Locale format-error keys already logged once.
    logged_errors: BTreeSet<String>,
}

impl RunnerUi {
    pub fn new(host: ui::Host, viewport: [u32; 2]) -> RunnerUi {
        RunnerUi {
            feed: UiFeed::new(viewport),
            host,
            tree: UiTree::default(),
            capture: false,
            pointer_suppressed: false,
            tab_focus: None,
            logged_errors: BTreeSet::new(),
        }
    }

    pub fn tab_focus(&self) -> Option<(WidgetId, u16)> {
        self.tab_focus
    }

    pub fn strings(&self) -> ui::Strings<'_> {
        self.host.strings()
    }

    pub fn log_string_errors(&mut self, errors: Vec<String>) {
        for key in errors {
            if self.logged_errors.insert(key.clone()) {
                let msg = format!("locale format error for key {key:?}");
                eprintln!("{msg}");
                #[cfg(target_os = "android")]
                android_native::app::log_error(&msg);
            }
        }
    }

    /// Builds the semantic accessibility tree for `state` and logs any new locale format errors once.
    pub fn a11y_tree<G: Game>(&mut self, state: &G::State, live: &[LiveEntry]) -> A11yTree {
        let tree = UiTree::of::<G>(state);
        let mut errors = Vec::new();
        let built = self
            .host
            .a11y_tree(&tree, &G::view(state), self.tab_focus, live, |e| errors = e);
        self.log_string_errors(errors);
        built
    }

    /// Translates and queues one screen-reader action against the current state's UI tree.
    pub fn queue_a11y<G: Game>(
        &mut self,
        state: &G::State,
        target: &A11yNode,
        action: &A11yAction,
    ) -> Option<ui::UiCue> {
        let tree = UiTree::of::<G>(state);
        self.host
            .dispatch_a11y(&tree, &G::view(state), target, action, &mut self.tab_focus)
    }

    /// Lays out on `setup`'s screen and maps pointers through its frame from now on (E5 rules 7 and 12).
    pub fn set_screen(&mut self, setup: game::ScreenSetup) {
        self.feed.set_screen(setup);
        self.host.env.screen = setup.screen;
    }

    pub fn host(&self) -> &ui::Host {
        &self.host
    }

    pub fn host_mut(&mut self) -> &mut ui::Host {
        &mut self.host
    }

    /// Reads one frame's host events for a drawable of `viewport` pixels.
    pub fn ingest(&mut self, events: &[HostEvent], viewport: [u32; 2]) {
        self.pointer_suppressed = false;
        self.feed.set_viewport(viewport);
        self.feed.ingest(events, self.host.editing());
        if self.feed.take_blur() {
            self.host.blur();
        }
    }

    /// Cancels active UI presses, drags, hover, touches, queued text, text editing, and pointer
    /// buttons/wheel without firing release actions, and suppresses pointer hover until the next
    /// frame's `ingest` (for example while the developer console is open).
    pub fn clear_pointer(&mut self) {
        self.pointer_suppressed = true;
        self.feed.clear_pointer();
        self.host.blur();
    }

    /// Resolves one due tick of `G` from `state` (the pre-tick state) into `inputs`, the tick's live sample, and
    /// returns the presentation cues for the audio player.
    pub fn tick<G: Game>(&mut self, state: &G::State, inputs: &mut Inputs) -> Vec<ui::UiCue> {
        let fed = self.feed.take_tick();
        let tree = UiTree::of::<G>(state);
        let view = G::view(state);
        let pointer = if self.pointer_suppressed {
            ui::UiPointer::default()
        } else {
            fed.pointer
        };
        self.host
            .resolve(&tree, &view, pointer, &fed.touches, &fed.text, inputs)
    }

    /// Moves presentation on by `dt_ms` for the state about to be drawn, and returns the capture to send to the
    /// input when editing a text field started or ended.
    pub fn frame<G: Game>(&mut self, state: &G::State, dt_ms: u32) -> Option<Capture> {
        self.tree = UiTree::of::<G>(state);
        self.host.advance(&self.tree, dt_ms);
        let editing = self.host.editing();
        (editing != self.capture).then(|| {
            self.capture = editing;
            match editing {
                true => Capture::TextField,
                false => Capture::Play,
            }
        })
    }

    /// A new session started (E4 rule 16): presses, drags, the tooltip, focus state and text editing end, and the
    /// last tree is dropped. Returns the capture to send to the input when a text field was being edited.
    pub fn new_session(&mut self) -> Option<Capture> {
        self.pointer_suppressed = false;
        self.tab_focus = None;
        self.host.blur();
        self.tree = UiTree::default();
        std::mem::take(&mut self.capture).then_some(Capture::Play)
    }

    /// Whether `draw` appends anything this frame.
    pub fn shows(&self) -> bool {
        !self.tree.is_empty() || !self.host.view().disappearing().is_empty()
    }

    /// Appends the UI of the state `frame` saw to `out`, after the game's items, and returns new warnings.
    pub fn draw<G: Game>(&mut self, state: &G::State, out: &mut DrawList) -> Vec<ui::UiWarning> {
        self.host.draw(&self.tree, &G::view(state), out)
    }
}

/// Merges announcement specs with precedence `AudioConfig < Game::announcements() < Play::announcements`.
/// Preserves `emit_caption = true` when a higher-precedence rule overrides a captioned `AudioConfig` sound.
/// Also returns the set of event kinds whose winning rule came from `AudioConfig`.
pub fn merge_announcements(
    audio_rules: &[AnnouncementSpec],
    game_rules: &[game::a11y::Announcement],
    play_rules: &[AnnouncementSpec],
) -> (Vec<AnnouncementSpec>, BTreeSet<String>) {
    let mut map: BTreeMap<String, AnnouncementSpec> = BTreeMap::new();
    let mut audio_owned = BTreeSet::new();
    for rule in audio_rules {
        audio_owned.insert(rule.event.clone());
        map.insert(rule.event.clone(), rule.clone());
    }
    let mut insert_override = |mut rule: AnnouncementSpec| {
        if audio_owned.remove(&rule.event)
            && map.get(&rule.event).is_some_and(|prev| prev.emit_caption)
        {
            rule.emit_caption = true;
        }
        map.insert(rule.event.clone(), rule);
    };
    for rule in game_rules {
        insert_override(AnnouncementSpec::from(rule));
    }
    for rule in play_rules {
        insert_override(rule.clone());
    }
    (map.into_values().collect(), audio_owned)
}
