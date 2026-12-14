//! Rich text in layout (Fixed rule 13 and the Clarifications): spans wrap greedily together at spaces; icons
//! are squares as tall as the line and prompts are their label in `small` text with 8 on each side, both
//! unbreakable; each text span keeps its colour role as its own runs.

use super::flow::px;
use game::SpriteId;
use game::buttons;
use game::text::FontChain;
use game::widget::{PromptControl, Span};

/// What one run of a rich text line draws.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunKind {
    Text {
        text: String,
        color: Option<&'static str>,
    },
    Icon {
        sprite: SpriteId,
        frame: u16,
    },
    Prompt {
        label: String,
    },
}

/// One run on line `line`, starting `x` raw units from the content's left edge and `w` wide.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub line: u16,
    pub x: i64,
    pub w: i64,
    pub kind: RunKind,
}

/// The label a prompt shows with no bindings to read: the keyboard's default keys, or a button bit's name.
/// Layout shows `UiEnv::prompts`, whose keyboard labels default to these.
pub fn headless_prompt(control: PromptControl) -> String {
    let name = match control {
        PromptControl::Confirm => "Enter",
        PromptControl::Back => "Esc",
        PromptControl::NextTab => "E",
        PromptControl::PrevTab => "Q",
        PromptControl::Button(buttons::ACTION) => "Action",
        PromptControl::Button(buttons::START) => "Start",
        PromptControl::Button(buttons::BACK) => "Back",
        PromptControl::Button(buttons::SECONDARY) => "Secondary",
        PromptControl::Button(buttons::RUN) => "Run",
        PromptControl::Button(buttons::INTERACT) => "Interact",
        PromptControl::Button(buttons::SLEEP) => "Sleep",
        PromptControl::Button(bits) => return format!("Button {bits}"),
    };
    name.to_string()
}

#[derive(Clone)]
enum Piece {
    Word(String),
    Space(String),
    Break,
    Box(RunKind),
}

struct Atom {
    span: usize,
    piece: Piece,
    w: i64,
}

/// The spans cut into words, spaces, line breaks and boxes, each with its width.
fn atoms(spans: &[(Span, String)], body: FontChain, small: FontChain) -> Vec<Atom> {
    let line = i64::from(body.line_height.0);
    let mut out = Vec::new();
    for (n, (span, text)) in spans.iter().enumerate() {
        let (piece, w) = match span {
            Span::Icon { sprite, frame } => {
                let kind = RunKind::Icon {
                    sprite: *sprite,
                    frame: *frame,
                };
                (Piece::Box(kind), line)
            }
            Span::Prompt(_) => {
                let w = advances(small, text) + px(16);
                (
                    Piece::Box(RunKind::Prompt {
                        label: text.clone(),
                    }),
                    w,
                )
            }
            Span::Text { .. } => {
                let class = |c: char| match c {
                    '\n' => 2,
                    ' ' => 1,
                    _ => 0,
                };
                let mut word = String::new();
                for ch in text.chars() {
                    let last = word.chars().last().map(class);
                    if last.is_some_and(|l| l != class(ch) || l == 2) {
                        out.push(text_atom(n, std::mem::take(&mut word), body));
                    }
                    word.push(ch);
                }
                if !word.is_empty() {
                    out.push(text_atom(n, word, body));
                }
                continue;
            }
        };
        out.push(Atom { span: n, piece, w });
    }
    out
}

/// The sum of the advances of `s`, spaces included (a measured line drops its trailing spaces).
fn advances(font: FontChain, s: &str) -> i64 {
    let each = s.chars().filter(|&c| c != '\r');
    each.map(|c| i64::from(font.glyph(c).advance.0)).sum()
}

fn text_atom(span: usize, s: String, font: FontChain) -> Atom {
    let w = advances(font, &s);
    let piece = match s.chars().next() {
        Some('\n') => Piece::Break,
        Some(' ') => Piece::Space(s),
        _ => Piece::Word(s),
    };
    Atom { span, piece, w }
}

/// Lays `spans` (each with its resolved text: the text, or the prompt's label) out at `width`: the runs and the
/// widest line.
pub fn wrap_rich(
    spans: &[(Span, String)],
    width: i64,
    body: FontChain,
    small: FontChain,
) -> (Vec<Run>, u16, i64) {
    let all = atoms(spans, body, small);
    let mut lines: Vec<Vec<&Atom>> = vec![Vec::new()];
    let (mut at, mut pending) = (0, Vec::new());
    let mut i = 0;
    while i < all.len() {
        match all[i].piece {
            Piece::Break => {
                lines.push(Vec::new());
                (at, i) = (0, i + 1);
                pending.clear();
                continue;
            }
            Piece::Space(_) => {
                pending.push(&all[i]);
                i += 1;
                continue;
            }
            _ => {}
        }
        let end = (i..all.len())
            .find(|&k| matches!(all[k].piece, Piece::Space(_) | Piece::Break))
            .unwrap_or(all.len());
        let group = &all[i..end];
        let gw: i64 = group.iter().map(|a| a.w).sum();
        let spaces: i64 = pending.iter().map(|a| a.w).sum();
        let line = lines.last_mut().expect("there is always a line");
        if !line.is_empty() && at + spaces + gw > width {
            lines.push(group.iter().collect());
            at = gw;
        } else {
            line.append(&mut pending);
            line.extend(group);
            at += spaces + gw;
        }
        pending.clear();
        i = end;
    }
    let mut runs: Vec<Run> = Vec::new();
    let mut widest = 0;
    for (n, line) in lines.iter().enumerate() {
        let mut x = 0;
        let mut prev: Option<usize> = None;
        for a in line {
            let merge = prev == Some(a.span) && !matches!(a.piece, Piece::Box(_));
            match (&a.piece, runs.last_mut()) {
                (Piece::Word(s) | Piece::Space(s), Some(run)) if merge => {
                    if let RunKind::Text { text, .. } = &mut run.kind {
                        text.push_str(s);
                    }
                    run.w += a.w;
                }
                (Piece::Word(s) | Piece::Space(s), _) => runs.push(Run {
                    line: n as u16,
                    x,
                    w: a.w,
                    kind: RunKind::Text {
                        text: s.clone(),
                        color: match &spans[a.span].0 {
                            Span::Text { color, .. } => *color,
                            _ => None,
                        },
                    },
                }),
                (Piece::Box(kind), _) => runs.push(Run {
                    line: n as u16,
                    x,
                    w: a.w,
                    kind: kind.clone(),
                }),
                (Piece::Break, _) => {}
            }
            prev = (!matches!(a.piece, Piece::Box(_))).then_some(a.span);
            x += a.w;
        }
        widest = widest.max(x);
    }
    (runs, lines.len() as u16, widest)
}
