//! Typewriter text and a dialogue box (QW-3), on the simulation side so replays reproduce them exactly.
//!
//! A game keeps a [`Typewriter`] in its state, calls [`Typewriter::advance`] once per tick from `tick`, calls
//! [`Typewriter::skip`] on its confirm input while the line is still typing, and moves to the next line on a confirm
//! once [`Typewriter::done`]. `Game::ui` then declares [`dialogue_box`] with [`Typewriter::visible`] text.
//!
//! The revealed text must come from recorded data, the game's config or state, never from the host's strings or
//! locale: its length decides when a confirm skips and when it advances, so it is simulation input. A localized game
//! makes its language a config field. Text is revealed by `char`, not by grapheme cluster, so a combining mark can
//! show one step after its base letter.

use crate::widget::{Node, PromptControl, Size, Span};
use crate::{HashState, StateHasher};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Text revealed a few characters a second, counted in sim ticks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Typewriter {
    /// Ticks since the line started.
    pub elapsed: u32,
    /// Characters a second; 0 shows the whole line at once.
    pub cps: u16,
    /// Set by [`Typewriter::skip`]: the whole line shows.
    pub skipped: bool,
}

impl Typewriter {
    /// A line starting now, revealing `cps` characters a second.
    pub fn new(cps: u16) -> Typewriter {
        Typewriter {
            elapsed: 0,
            cps,
            skipped: false,
        }
    }

    /// One tick passes. Call it once from `Game::tick`.
    pub fn advance(&mut self) {
        self.elapsed = self.elapsed.saturating_add(1);
    }

    /// Shows the whole line now.
    pub fn skip(&mut self) {
        self.skipped = true;
    }

    /// Starts a new line at the same speed.
    pub fn restart(&mut self) {
        *self = Typewriter::new(self.cps);
    }

    /// How many characters of `text` show at `tick_rate` ticks a second: all of them when skipped, when `cps` is
    /// 0 or when `tick_rate` is 0, else `elapsed * cps / tick_rate` rounded down, at most the line's length.
    pub fn shown(&self, text: &str, tick_rate: u32) -> usize {
        let all = text.chars().count();
        if self.skipped || self.cps == 0 || tick_rate == 0 {
            return all;
        }
        let n = u64::from(self.elapsed) * u64::from(self.cps) / u64::from(tick_rate);
        usize::try_from(n).map_or(all, |n| n.min(all))
    }

    /// The part of `text` that shows, cut on a character boundary.
    pub fn visible<'a>(&self, text: &'a str, tick_rate: u32) -> &'a str {
        let n = self.shown(text, tick_rate);
        text.char_indices()
            .nth(n)
            .map_or(text, |(at, _)| &text[..at])
    }

    /// True once every character of `text` shows.
    pub fn done(&self, text: &str, tick_rate: u32) -> bool {
        self.shown(text, tick_rate) == text.chars().count()
    }
}

impl HashState for Typewriter {
    fn hash(&self, h: &mut StateHasher) {
        h.write(&self.elapsed);
        h.write(&self.cps);
        h.write(&self.skipped);
    }
}

/// Lines the body keeps room for: one line of dialogue must fit in this many lines at the box's width.
pub const BODY_LINES: u8 = 4;
/// The body's least height in virtual pixels: four lines of the default theme's 24 px body text at 100%, so the
/// box does not grow while a line types out. At larger text scales the box grows to fit.
pub const BODY_MIN_HEIGHT: u16 = 120;

/// Declares a dialogue box in `node` with existing widgets: a `"dialog"` column 90% of its parent's width holding
/// the `speaker`'s name (class `"heading"`), the `text` shown so far (wrapped to at most [`BODY_LINES`] lines,
/// at least [`BODY_MIN_HEIGHT`] high), and once `done` a confirm prompt (class `"small"`). Place it with the
/// caller's own `screen`, for example at `Place::safe(Anchor::Bottom)`.
pub fn dialogue_box(node: &mut Node, speaker: Option<&str>, text: &str, done: bool) {
    node.column(|box_| {
        if let Some(name) = speaker {
            box_.label(name).class("heading");
        }
        box_.label(text)
            .width(Size::Fill(1))
            .min(0, BODY_MIN_HEIGHT)
            .max_lines(BODY_LINES);
        // The prompt's row is always there, empty while typing, so the box keeps its size when the line ends.
        let prompt = if done {
            vec![Span::Prompt(PromptControl::Confirm)]
        } else {
            vec![Span::Text {
                text: " ".into(),
                color: None,
            }]
        };
        box_.rich(prompt).class("small");
    })
    .class("dialog")
    .width(Size::Percent(90))
    .padding([16, 24, 16, 24])
    .gap(8);
}
