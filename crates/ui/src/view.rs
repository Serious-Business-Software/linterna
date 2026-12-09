//! Host-owned presentation, keyed by widget id, never serialized into state. Later lanes add hover, press,
//! tweens, drag and tooltips; layout reads only the scroll offsets.

use fixed::{Fx, Vec2Fx};
use game::WidgetId;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UiView {
    scroll: BTreeMap<WidgetId, [Fx; 2]>,
    pub(crate) tooltip: Option<WidgetId>,
    pub(crate) drag: Option<(WidgetId, Vec2Fx)>,
    pub(crate) edit: Option<(WidgetId, String, String)>,
}

impl UiView {
    pub fn new() -> UiView {
        UiView::default()
    }

    /// How far the scroll area `id` is scrolled, in virtual pixels right and down; zero when never scrolled.
    /// Layout clamps it to the content.
    pub fn scroll(&self, id: WidgetId) -> [Fx; 2] {
        self.scroll.get(&id).copied().unwrap_or([Fx::ZERO; 2])
    }

    /// The widget whose tooltip shows, after a 300 ms touch hold on it.
    pub fn tooltip(&self) -> Option<WidgetId> {
        self.tooltip
    }

    /// The slot being dragged and where its ghost is, in Q16 virtual pixels.
    pub fn drag(&self) -> Option<(WidgetId, Vec2Fx)> {
        self.drag
    }

    /// The text field being edited, its uncommitted text and the IME composition in progress.
    pub fn edit(&self) -> Option<(WidgetId, &str, &str)> {
        self.edit
            .as_ref()
            .map(|(id, text, preedit)| (*id, text.as_str(), preedit.as_str()))
    }

    pub fn set_scroll(&mut self, id: WidgetId, offset: [Fx; 2]) {
        self.scroll.insert(id, offset);
    }
}
