//! Host-owned presentation, keyed by widget id, never serialized into state. Later lanes add hover, press,
//! tweens, drag and tooltips; layout reads only the scroll offsets.

use fixed::Fx;
use game::WidgetId;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UiView {
    scroll: BTreeMap<WidgetId, [Fx; 2]>,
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

    pub fn set_scroll(&mut self, id: WidgetId, offset: [Fx; 2]) {
        self.scroll.insert(id, offset);
    }
}
