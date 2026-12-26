//! A runner's UI (UI contract, Fixed rules 10, 17 and 18): the feed of host events and the `ui::Host`, shared by the
//! desktop window and the web player so both resolve and draw a game's widgets the same way.

mod sheet;

use crate::input::{Capture, HostEvent, TouchDesk, TouchPointer};
use crate::launch::{HostClock, LiveSession, ProfileStore};
use crate::ui_feed::UiFeed;
use game::{DrawList, Finger, Game, Inputs, UiTree, WidgetId, mouse_buttons};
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
    /// A service's sheet, which is up in place of the game's widgets (HS).
    sheet: Option<sheet::Shown>,
    /// A sheet opened or closed and the player still holds the button that did it.
    settling: bool,
    /// Whether a widget has the pointer's press, as of the last tick.
    pressed: bool,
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
            sheet: None,
            settling: false,
            pressed: false,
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

    /// The widgets that are up in `state`: the sheet's, or else the game's.
    fn tree_of<G: Game>(&self, state: &G::State) -> UiTree {
        (self.sheet.as_ref()).map_or_else(|| UiTree::of::<G>(state), sheet::Shown::tree)
    }

    /// [`RunnerUi::tick`] for a live session, whose services may put a sheet over the game. The game then gets no
    /// input, and the choice goes back to the service; the button that opens or answers a sheet does nothing else
    /// until it is let go.
    pub fn tick_live<G: Game, S: ProfileStore, C: HostClock>(
        &mut self,
        live: &mut LiveSession<G, S, C>,
        inputs: &mut Inputs,
    ) -> Vec<ui::UiCue> {
        let was_up = self.sheet.is_some();
        let asked = live.services_mut().and_then(|s| s.sheet());
        self.sheet = asked.map(|sheet| sheet::Shown::update(self.sheet.take(), sheet));
        self.settling |= was_up != self.sheet.is_some();
        self.settling &= sheet::holds(inputs);
        let game_inputs = sheet::withheld(inputs);
        let tree = self.tree_of::<G>(live.session().state());
        self.host.env.service_text = live.service_text().map(|services| {
            let known = |(key, id)| Some(((key, id), services.text(key, id)?));
            tree.service_texts().filter_map(known).collect()
        });
        if self.settling {
            *inputs = game_inputs;
        }
        let cues = self.tick::<G>(live.session().state(), inputs);
        let Some(sheet) = self.sheet.as_mut() else {
            return cues;
        };
        let chosen = sheet.act(&sheet.tree(), inputs);
        *inputs = game_inputs;
        if let (Some(choice), Some(services)) = (chosen, live.services_mut()) {
            services.choose(choice);
            self.settling = true;
        }
        cues
    }

    /// Keeps a tick's input from the game while a service's sheet has it, for a tick that does not go through
    /// [`RunnerUi::tick_live`], as when the app goes to the background.
    pub fn withhold(&self, inputs: &mut Inputs) {
        if self.sheet.is_some() || self.settling {
            *inputs = sheet::withheld(inputs);
        }
    }

    /// The fingers on the screen for the tick this UI has just had, or none while a sheet has the player's input. The
    /// finger that is the pointer is left out while a widget has it.
    pub fn fingers(&self, pointer: &mut TouchPointer) -> [Option<Finger>; 5] {
        if self.sheet.is_some() || self.settling {
            pointer.drop_fingers();
            return [None; 5];
        }
        pointer.take_fingers(self.pressed, |px| self.feed.screen_units(px))
    }

    /// Builds the semantic accessibility tree for `state` and logs any new locale format errors once.
    pub fn a11y_tree<G: Game>(&mut self, state: &G::State, live: &[LiveEntry]) -> A11yTree {
        let tree = self.tree_of::<G>(state);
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
        let tree = self.tree_of::<G>(state);
        self.host
            .dispatch_a11y(&tree, &G::view(state), target, action, &mut self.tab_focus)
    }

    /// The drawable's size in pixels, for a host that places the screen before it reads a frame's events.
    pub fn set_viewport(&mut self, viewport: [u32; 2]) {
        self.feed.set_viewport(viewport);
    }

    /// Lays out on `setup`'s screen, clear of what the device covers, and maps pointers through its frame from now on
    /// (E5 rules 7 and 12).
    pub fn set_screen(&mut self, setup: game::ScreenSetup) {
        self.feed.set_screen(setup);
        self.host.env.screen = setup.screen;
        self.host.env.safe_area = self.feed.safe_area();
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
        self.host.env.safe_area = self.feed.safe_area();
        if self.feed.take_blur() {
            self.host.blur();
        }
    }

    /// Whether a finger that lands at drawable pixel `px` is the widgets' ([`ui::Host::takes_touch`]).
    pub fn takes_touch<G: Game>(&self, state: &G::State, px: [f32; 2]) -> bool {
        let at = self.feed.project(px);
        at.is_some_and(|at| {
            let tree = self.tree_of::<G>(state);
            self.host.takes_touch(&tree, &G::view(state), at)
        })
    }

    /// Where on the drawable a touch reaches a text field, as `[left, top, right, bottom]` pixels, for the widgets
    /// drawn last.
    pub fn text_areas<G: Game>(&self, state: &G::State) -> Vec<[f32; 4]> {
        let fields = |w: &&game::widget::Widget| w.role == game::widget::Role::TextField;
        let mut fields = self.tree.widgets().iter().filter(fields).peekable();
        if fields.peek().is_none() {
            return Vec::new();
        }
        let (laid, _) = self.host.layout(&self.tree, &G::view(state));
        let areas = fields.filter_map(|w| laid.touch_area(w.id?));
        areas.map(|area| self.feed.on_drawable(area)).collect()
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
        let tree = self.tree_of::<G>(state);
        let view = G::view(state);
        let pointer = if self.pointer_suppressed {
            ui::UiPointer::default()
        } else {
            fed.pointer
        };
        let left = |inputs: &Inputs| {
            let held = inputs.mouse.map_or(0, |mouse| mouse.buttons);
            held & mouse_buttons::LEFT != 0
        };
        let held = left(inputs);
        let cues = (self.host).resolve(&tree, &view, pointer, &fed.touches, &fed.text, inputs);
        self.pressed = held && !left(inputs);
        cues
    }

    /// Moves presentation on by `dt_ms` for the state about to be drawn, and returns the capture to send to the
    /// input when editing a text field started or ended.
    pub fn frame<G: Game>(&mut self, state: &G::State, dt_ms: u32) -> Option<Capture> {
        self.tree = self.tree_of::<G>(state);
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

    /// Appends the touch controls after [`RunnerUi::draw`], except where a finger could not reach them because a menu
    /// or a dialog takes every touch. The screen that adjusts them always shows.
    pub fn draw_touch(&self, desk: &TouchDesk, out: &mut DrawList) {
        if desk.is_adjusting() || !self.host.takes_every_touch(&self.tree) {
            let strings = self.strings();
            desk.draw(&|key| strings.optional(key, &Default::default()), out);
        }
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
