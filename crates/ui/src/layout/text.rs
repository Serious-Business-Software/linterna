//! Text in layout (Fixed rule 13): the packed size a widget's style asks for, wrapping with
//! `game::text::layout`, `max_lines` with an ellipsis, and the content sizes of the text controls
//! (Clarifications).

use super::PX;
use super::flow::{Ctx, px};
use super::rich::{Run, RunKind, wrap_rich};
use crate::UiWarning;
use fixed::Fx;
use game::text::{Align, FontChain, layout, measure};
use game::widget::{Role, Span};

/// What a text widget shows once laid out: the packed size and each line's text (tabs have one line per tab).
/// Rich text also has its runs; its lines are the runs' text, with prompts' labels and nothing for icons.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextBox {
    pub px: u16,
    pub lines: Vec<String>,
    pub runs: Vec<Run>,
}

/// What a label cut short by `max_lines` ends with: three full stops.
pub const ELLIPSIS: &str = "...";

/// Raw units rounded up to a whole pixel, so text never loses a fraction to the floor of an edge.
fn ceil_px(raw: i64) -> i64 {
    (raw + PX - 1).div_euclid(PX) * PX
}

fn fx(v: i64) -> Fx {
    Fx(v.clamp(0, i64::from(i32::MAX)) as i32)
}

pub(crate) fn width_of(font: FontChain, text: &str) -> i64 {
    ceil_px(i64::from(measure(font, text).0))
}

/// `text`'s lines wrapped at `width`, cut to `max_lines` (0 for no limit) with the last ending in the ellipsis.
fn wrap(font: FontChain, text: &str, width: i64, max_lines: u8) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let laid = layout(font, text, Some(fx(width)), Align::Left);
    let mut lines: Vec<String> = laid
        .lines
        .iter()
        .map(|l| chars[l.start..l.end].iter().collect())
        .collect();
    let max = usize::from(max_lines);
    if max > 0 && lines.len() > max {
        lines.truncate(max);
        let mut last: Vec<char> = lines.pop().unwrap_or_default().chars().collect();
        loop {
            let kept: String = last.iter().collect();
            let line = format!("{}{ELLIPSIS}", kept.trim_end());
            if last.is_empty() || width_of(font, &line) <= width {
                lines.push(line);
                break;
            }
            last.pop();
        }
    }
    lines
}

impl Ctx<'_> {
    /// The theme's font chain at the packed size for `style`, with one `FontSize` warning per wanted size it
    /// differs from.
    fn font(&mut self, style: &str) -> FontChain<'static> {
        let wanted = self.theme.scaled_px(style, self.env.text_scale);
        let used = crate::theme::packed_in(self.theme.font(), wanted);
        let warning = UiWarning::FontSize { wanted, used };
        if used != wanted && !self.warnings.contains(&warning) {
            self.warnings.push(warning);
        }
        let font = self.theme.font();
        font.chain(used).expect("packed_in names a packed size")
    }

    /// The strings widget `i` shows: each tab's label, a field's value, or its label.
    fn strings_of(&self, i: usize) -> Vec<String> {
        let w = self.widget(i);
        match w.role {
            Role::Tabs => w
                .spans
                .iter()
                .filter_map(|s| match s {
                    Span::Text { text, .. } => Some(self.strings.text(text)),
                    _ => None,
                })
                .collect(),
            Role::TextField => vec![w.text.clone().unwrap_or_default()],
            _ => w.label.iter().map(|l| self.strings.text(l)).collect(),
        }
    }

    /// Lays out widget `i`'s text for a content `width`, keeps it for drawing and returns the content size.
    pub fn text(&mut self, i: usize, width: i64) -> [i64; 2] {
        let font = self.font(self.theme.text_style(self.widget(i).class));
        let (role, max_lines) = (self.widget(i).role, self.widget(i).max_lines);
        let line = i64::from(font.line_height.0);
        let all = self.strings_of(i);
        let joined = all.concat();
        let widest = |lines: &[String]| lines.iter().map(|l| width_of(font, l)).max();
        let tall = |lines: &[String]| ceil_px(line * lines.len() as i64);
        let (lines, size) = match role {
            Role::Rich => return self.rich(i, width, font),
            Role::Tabs => {
                let gaps = px(4) * (all.len() as i64 - 1).max(0);
                let tabs: i64 = all.iter().map(|t| width_of(font, t) + px(40)).sum();
                let h = (ceil_px(line) + px(20)).max(px(48)) + px(4);
                (all, [tabs + gaps, h])
            }
            Role::TextField => (all, [px(320), ceil_px(line)]),
            Role::Toggle => {
                let lines = wrap(font, &joined, (width - px(44)).max(0), max_lines);
                let size = [
                    px(44) + widest(&lines).unwrap_or(0),
                    tall(&lines).max(px(32)),
                ];
                (lines, size)
            }
            Role::Slider => {
                let lines = wrap(font, &joined, width, max_lines);
                let size = [
                    widest(&lines).unwrap_or(0).max(px(240)),
                    tall(&lines) + px(40),
                ];
                (lines, size)
            }
            _ => {
                let lines = wrap(font, &joined, width, max_lines);
                let size = [widest(&lines).unwrap_or(0), tall(&lines)];
                (lines, size)
            }
        };
        let px = font.px;
        let runs = Vec::new();
        self.texts[i] = Some(TextBox { px, lines, runs });
        size
    }

    /// Widget `i`'s spans wrapped together at `width` (Clarifications' rich text).
    fn rich(&mut self, i: usize, width: i64, body: FontChain<'static>) -> [i64; 2] {
        let small = self.font("small");
        let spans: Vec<_> = self.widget(i).spans.clone();
        let spans: Vec<_> = spans
            .into_iter()
            .map(|s| {
                let text = match &s {
                    Span::Text { text, .. } => self.strings.text(text),
                    Span::Prompt(c) => self.env.prompts.label(*c, self.env.last_input),
                    Span::Icon { .. } => String::new(),
                };
                (s, text)
            })
            .collect();
        let (runs, count, widest) = wrap_rich(&spans, width, body, small);
        let mut lines = vec![String::new(); usize::from(count)];
        for run in &runs {
            match &run.kind {
                RunKind::Text { text, .. } => lines[usize::from(run.line)].push_str(text),
                RunKind::Prompt { label } => lines[usize::from(run.line)].push_str(label),
                RunKind::Icon { .. } => {}
            }
        }
        let height = ceil_px(i64::from(body.line_height.0) * i64::from(count));
        self.texts[i] = Some(TextBox {
            px: body.px,
            lines,
            runs,
        });
        [ceil_px(widest), height]
    }

    /// Reports `Overflow` for widget `i`, once per id and key in a layout.
    pub fn overflow(&mut self, i: usize) {
        let w = self.widget(i);
        let warning = UiWarning::Overflow {
            id: w.id,
            key: w.key,
        };
        if !self.warnings.contains(&warning) {
            self.warnings.push(warning);
        }
    }
}
