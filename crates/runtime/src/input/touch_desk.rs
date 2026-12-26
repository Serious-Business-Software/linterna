//! Everything a host needs for the touch controls (TC-8): the pad, the player's saved layout, and the screen that
//! adjusts it with the two ways to open it. The host passes it fingers and time, asks it once a frame whether the game
//! must get no input ([`TouchDesk::holds_off`]) and draws it over the game.

use game::platform::TouchMode;
use game::touch_controls::{TouchControls, TouchLayout};
use game::{DrawList, Game, ScreenSetup};

use super::{
    ContactId, DeviceEvent, TouchEditor, TouchPad, TouchPhase, TouchStore, decode_touch_layout,
    encode_touch_layout,
};

/// How long a finger holds Start or Pause to open the adjusting screen, in nanoseconds.
const HOLD_NS: u64 = 2_000_000_000;
/// The most one frame adds to the hold, so a stalled frame does not open the screen.
const FRAME_NS: u64 = 100_000_000;

/// Whose a finger is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finger {
    /// The game's own: a widget, a gesture or the look of a 3D game.
    Game,
    /// The touch controls', which press their keys. Gestures may still read it.
    Controls,
    /// The adjusting screen's. Nothing else may read it.
    Adjusting,
}

/// The touch controls of a game as its host runs them.
pub struct TouchDesk {
    pad: TouchPad,
    mode: TouchMode,
    adjustable: bool,
    store: Option<Box<dyn TouchStore>>,
    /// The layout in force, and the one in the store.
    layout: TouchLayout,
    saved: TouchLayout,
    editor: Option<TouchEditor>,
    /// The finger that holds Start or Pause, and for how long.
    hold: Option<(ContactId, u64)>,
    /// Every finger that is down and not ignored.
    down: Vec<ContactId>,
    /// Fingers that were down when the screen opened or closed or the window changed. Nobody gets them until they
    /// land again: an end that never comes blocks nothing.
    ignored: Vec<ContactId>,
    /// Fingers that landed somewhere the controls do not reach. They stay the game's until they lift.
    others: Vec<ContactId>,
    closed: bool,
    changed: bool,
    problems: Vec<String>,
}

impl TouchDesk {
    /// The controls of `mode`, hidden until the first touch. `adjustable` is `Game::TOUCH_ADJUST` in live play and
    /// false in a replay; only then is the layout read from `store` and may the player change it.
    pub fn new(mode: TouchMode, adjustable: bool, store: Option<Box<dyn TouchStore>>) -> Self {
        let mut desk = Self {
            pad: match mode {
                TouchMode::DualControls => TouchPad::dual([1280, 720]),
                TouchMode::Pinball => TouchPad::pinball([720, 1280]),
                _ => TouchPad::new([1280, 720]),
            },
            mode,
            adjustable: adjustable && has_pad(mode),
            store,
            layout: TouchLayout::default(),
            saved: TouchLayout::default(),
            editor: None,
            hold: None,
            down: Vec::new(),
            ignored: Vec::new(),
            others: Vec::new(),
            closed: false,
            changed: false,
            problems: Vec::new(),
        };
        if desk.adjustable {
            desk.read();
        }
        desk
    }

    /// The controls of `G`, on its screen. `live` is false in a replay, whose keys are recorded.
    pub fn for_game<G: Game>(live: bool, store: Option<Box<dyn TouchStore>>) -> Self {
        let mut desk = Self::new(G::TOUCH, live && G::TOUCH_ADJUST, store);
        desk.set_screen(ScreenSetup {
            screen: G::SCREEN,
            ..ScreenSetup::default()
        });
        desk
    }

    fn read(&mut self) {
        match self.store.as_ref().map(|store| store.load()) {
            Some(Ok(Some(text))) => {
                let (layout, problems) = decode_touch_layout(&text);
                self.problems.extend(problems);
                self.saved = layout;
                self.set_layout(layout);
            }
            Some(Err(problem)) => self.problems.push(problem),
            Some(Ok(None)) | None => {}
        }
    }

    fn save(&mut self) {
        if self.layout == self.saved {
            return;
        }
        if let Some(store) = self.store.as_mut() {
            match store.save(&encode_touch_layout(&self.layout)) {
                Ok(()) => self.saved = self.layout,
                Err(problem) => self.problems.push(problem),
            }
        }
    }

    fn set_layout(&mut self, layout: TouchLayout) {
        self.changed |= layout != self.layout;
        self.layout = layout;
        self.pad.adjust(layout);
    }

    /// What went wrong with the saved layout since the last call, for the host's log.
    pub fn take_problems(&mut self) -> Vec<String> {
        std::mem::take(&mut self.problems)
    }

    pub fn set_viewport(&mut self, viewport: [u32; 2]) {
        self.pad.set_viewport(viewport);
        self.follow_view();
    }

    pub fn set_screen(&mut self, setup: ScreenSetup) {
        self.pad.set_screen(setup);
        self.follow_view();
    }

    fn follow_view(&mut self) {
        let view = self.pad.view();
        if let Some(editor) = self.editor.as_mut()
            && editor.view() != view
        {
            editor.set_view(view);
            self.changed = true;
        }
    }

    pub fn show(&mut self) {
        self.pad.show();
    }

    pub fn hide(&mut self) {
        self.pad.hide();
    }

    /// Something of it is on the screen.
    pub fn is_shown(&self) -> bool {
        self.pad.is_shown() || self.is_adjusting()
    }

    /// The adjusting screen is open.
    pub fn is_adjusting(&self) -> bool {
        self.editor.is_some()
    }

    /// Where the controls are, for [`DrawCtx::touch`](game::progress::DrawCtx); `None` in a mode without any.
    pub fn controls(&self) -> Option<TouchControls> {
        has_pad(self.mode).then(|| self.pad.controls())
    }

    /// A finger at drawable pixel `px` would be on a control that is on the screen.
    pub fn is_on_control(&self, px: [f32; 2]) -> bool {
        has_pad(self.mode) && self.pad.is_shown() && self.pad.is_on_control(px)
    }

    /// The controls have moved since the last call, so a game that draws its own must be drawn again.
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// One touch in drawable pixels. True when the game's other readers of touches may have it too; false when it
    /// belongs to the adjusting screen.
    pub fn contact(&mut self, id: ContactId, phase: TouchPhase, px: [f32; 2]) -> bool {
        self.down.retain(|finger| *finger != id);
        let ignored = self.ignored.contains(&id);
        if ignored && phase != TouchPhase::Move {
            self.ignored.retain(|finger| *finger != id);
        }
        if ignored && phase != TouchPhase::Start {
            return false;
        }
        if !matches!(phase, TouchPhase::End | TouchPhase::Cancel) {
            self.down.push(id);
        }
        if let Some(editor) = self.editor.as_mut() {
            editor.contact(id, phase, self.pad.to_screen(px));
            let (layout, done) = (*editor.layout(), editor.is_done());
            self.set_layout(layout);
            if done {
                self.finish();
            }
            return false;
        }
        if has_pad(self.mode) {
            self.pad.contact(id, phase, px);
        }
        let alone = self.down == [id];
        if phase == TouchPhase::Start || !alone {
            self.hold = (alone && self.pad.opens_adjusting(id)).then_some((id, 0));
        }
        true
    }

    /// One touch in drawable pixels, where some places are not the controls': `on_other` says whether a finger landing
    /// there is a widget's. Such a finger shows the controls but presses none of them until it has lifted.
    pub fn finger(
        &mut self,
        (id, phase, px): (ContactId, TouchPhase, [f32; 2]),
        on_other: impl FnOnce([f32; 2]) -> bool,
    ) -> Finger {
        if phase == TouchPhase::Start && !self.is_adjusting() {
            self.others.retain(|finger| *finger != id);
            if on_other(px) {
                self.others.push(id);
                self.show();
            }
        }
        if self.others.contains(&id) {
            if matches!(phase, TouchPhase::End | TouchPhase::Cancel) {
                self.others.retain(|finger| *finger != id);
            }
            return Finger::Game;
        }
        match self.contact(id, phase, px) {
            true => Finger::Controls,
            false => Finger::Adjusting,
        }
    }

    /// Forgets the fingers that are the game's own and returns a cancel for each, for a host whose window changed
    /// under them.
    pub fn cancel_others(&mut self) -> impl Iterator<Item = DeviceEvent> + '_ {
        self.others.drain(..).map(|id| DeviceEvent::Touch {
            id,
            phase: TouchPhase::Cancel,
            px: [0.; 2],
        })
    }

    /// Time passed: a finger that has held Start or Pause long enough, alone, opens the adjusting screen.
    pub fn advance(&mut self, elapsed_ns: u64) {
        let Some((id, held_ns)) = self.hold else {
            return;
        };
        if !self.pad.opens_adjusting(id) {
            self.hold = None;
            return;
        }
        let held_ns = held_ns + elapsed_ns.min(FRAME_NS);
        self.hold = Some((id, held_ns));
        if held_ns >= HOLD_NS {
            self.hold = None;
            self.request();
        }
    }

    /// Opens the adjusting screen, if the controls are on the screen and may be adjusted.
    pub fn request(&mut self) {
        if !self.adjustable || !self.pad.is_shown() || self.is_adjusting() {
            return;
        }
        self.release_all();
        self.ignored.append(&mut self.down);
        let (screen, view) = (self.pad.screen(), self.pad.view());
        self.editor = Some(TouchEditor::new(self.mode, self.layout, screen, view));
    }

    /// Closes the adjusting screen and saves the layout, as its Done button does.
    pub fn finish(&mut self) {
        if self.editor.take().is_some() {
            self.closed = true;
            self.ignored.append(&mut self.down);
            self.save();
        }
    }

    /// Whether the game must get no input and no tick this frame, for the host to ask once a frame: while the
    /// adjusting screen is open and in the first frame after it closed.
    pub fn holds_off(&mut self) -> bool {
        std::mem::take(&mut self.closed) || self.is_adjusting()
    }

    /// Lifts every finger from the controls. A drag on the adjusting screen goes on.
    pub fn release_all(&mut self) {
        self.hold = None;
        self.pad.release_all();
    }

    /// The window has another size or the game's screen another place in it: lifts every finger from everything,
    /// because a pixel now means another spot. A finger that is still on the glass does nothing until it lands again.
    pub fn let_go(&mut self) {
        self.release_all();
        for &id in &self.down {
            if let Some(editor) = self.editor.as_mut() {
                editor.contact(id, TouchPhase::Cancel, [0.; 2]);
            }
        }
        self.ignored.append(&mut self.down);
    }

    /// The app left the foreground: lifts every finger from everything, since their ends may never be told, and saves
    /// a layout that is being adjusted.
    pub fn leave(&mut self) {
        self.release_all();
        self.ignored.clear();
        self.others.clear();
        for id in std::mem::take(&mut self.down) {
            if let Some(editor) = self.editor.as_mut() {
                editor.contact(id, TouchPhase::Cancel, [0.; 2]);
            }
        }
        self.save();
    }

    /// Appends the keys that changed, as [`TouchPad::drain`] does.
    pub fn drain(&mut self, out: &mut Vec<DeviceEvent>) {
        self.pad.drain(out);
    }

    /// Draws what is shown, with the adjusting screen's words from `word` ([`TouchEditor::draw`]).
    pub fn draw(&self, word: &dyn Fn(&str) -> Option<String>, out: &mut DrawList) {
        if self.is_shown() {
            // A control can be in a bar beside the game's frame, where the player has to see it.
            out.past_frame();
        }
        self.pad.draw(out);
        if let Some(editor) = self.editor.as_ref() {
            editor.draw(word, out);
        }
    }
}

/// `mode` has controls that press keys: every one whose fingers are not the game's own.
fn has_pad(mode: TouchMode) -> bool {
    !mode.is_pointer()
}
