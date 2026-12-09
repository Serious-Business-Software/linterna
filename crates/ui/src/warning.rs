//! What layout, strings and drawing report instead of failing.

use game::WidgetId;
use game::widget::TreeWarning;
use locale::Locale;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UiWarning {
    Tree(TreeWarning),
    /// Content that does not fit its rectangle, once per widget and locale.
    Overflow {
        id: Option<WidgetId>,
        key: &'static str,
    },
    MissingKey(String),
    MissingSprite(String),
    /// A text size the font is not packed at; `used` is the packed size drawn instead (Fixed rule 13).
    FontSize {
        wanted: u16,
        used: u16,
    },
    RtlUnsupported(Locale),
    LowResolutionText,
}
