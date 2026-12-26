//! The on-screen touch controls in the browser (TC-10): which finger goes to the widgets, to the controls or to a
//! 3D game's look, and the page storage that keeps the player's layout. Plain code, so it is tested off the browser.

use crate::settings::Storage;
use game::Game;
use game::platform::{Platform, TouchMode};
use runtime::input::{ContactId, DeviceEvent, TouchDesk, TouchPhase, TouchPointer, TouchStore};

/// Keeps one game's touch layout in the page's storage, apart from the key bindings every game of the page shares.
pub struct PageTouchLayout<S> {
    storage: S,
    key: String,
}

impl<S: Storage> PageTouchLayout<S> {
    pub fn new(storage: S, game: &str) -> Self {
        Self {
            storage,
            key: format!("linterna.touch.{game}"),
        }
    }
}

impl<S: Storage> TouchStore for PageTouchLayout<S> {
    fn load(&self) -> Result<Option<String>, String> {
        self.storage.get(&self.key)
    }

    fn save(&mut self, text: &str) -> Result<(), String> {
        self.storage.set(&self.key, text)
    }
}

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

/// The touch controls of a game in the browser, with the fingers they leave alone.
pub struct WebTouchControls {
    pub desk: TouchDesk,
    /// The first finger as the pointer, in the mode that has both.
    pointer: Option<TouchPointer>,
    /// Fingers that landed somewhere the controls do not reach. They stay the game's until they lift.
    others: Vec<ContactId>,
    /// The game's mode has controls and the player is playing, not watching.
    live: bool,
}

impl WebTouchControls {
    /// The controls of `G`. `live` is false when a recording plays: then no finger is theirs.
    pub fn for_game<G: Game>(live: bool, store: Option<Box<dyn TouchStore>>) -> Self {
        Self {
            desk: TouchDesk::for_game::<G>(live, store),
            pointer: (G::TOUCH == TouchMode::DualControls).then(TouchPointer::default),
            others: Vec::new(),
            live: live && !G::TOUCH.is_pointer(),
        }
    }

    /// The page turned out to be on a phone, or not. On a phone the controls show from the first frame, and `platform`
    /// says that the player touches, as the app's does.
    pub fn on_device(&mut self, phone: bool, platform: &mut Platform) {
        if phone && !platform.mobile {
            (platform.touch, platform.last_input) = (true, Platform::touch_screen().last_input);
            if self.live {
                self.desk.show();
            }
        }
        platform.mobile = phone;
    }

    /// One touch in drawable pixels. `on_widget` says whether a finger landing there is the widgets'. With `look`, the
    /// game turns its view with a finger, so only one that lands on a control is the controls'.
    pub fn contact(
        &mut self,
        (id, phase, px): (ContactId, TouchPhase, [f32; 2]),
        look: bool,
        on_widget: impl FnOnce([f32; 2]) -> bool,
    ) -> Finger {
        if !self.live {
            return Finger::Game;
        }
        if phase == TouchPhase::Start && !self.desk.is_adjusting() {
            self.others.retain(|finger| *finger != id);
            if (look && !self.desk.is_on_control(px)) || on_widget(px) {
                self.others.push(id);
                self.desk.show();
            }
        }
        if self.others.contains(&id) {
            if matches!(phase, TouchPhase::End | TouchPhase::Cancel) {
                self.others.retain(|finger| *finger != id);
            }
            return Finger::Game;
        }
        let adjusting = self.desk.is_adjusting();
        if !self.desk.contact(id, phase, px) {
            // The desk forgot this finger when the window changed, but the game was told that it landed, so it is told
            // of the cancel.
            return match phase == TouchPhase::Cancel && !adjusting {
                true => Finger::Controls,
                false => Finger::Adjusting,
            };
        }
        if let Some(pointer) = self.pointer.as_mut() {
            pointer.contact(id, phase, px);
        }
        Finger::Controls
    }

    /// Lifts every finger from the keys and the pointer, for a frame whose input the game must not get.
    pub fn release_all(&mut self) {
        self.desk.release_all();
        if let Some(pointer) = self.pointer.as_mut() {
            pointer.release_all();
        }
    }

    /// The window changed under the fingers: they let go of everything until they land again. The cancels that
    /// [`TouchQueue::let_go`](crate::touch::TouchQueue::let_go) sends end those that were a widget's.
    pub fn let_go(&mut self) {
        self.desk.let_go();
        if let Some(pointer) = self.pointer.as_mut() {
            pointer.let_go();
        }
    }

    /// The page was hidden or lost focus: lifts every finger, since their ends may never be told.
    pub fn leave(&mut self) {
        self.desk.leave();
        self.release_all();
        self.others.clear();
    }

    /// Appends the keys and the pointer's moves since the last call.
    pub fn drain(&mut self, out: &mut Vec<DeviceEvent>) {
        self.desk.drain(out);
        if let Some(pointer) = self.pointer.as_mut() {
            pointer.drain(out);
        }
    }
}
