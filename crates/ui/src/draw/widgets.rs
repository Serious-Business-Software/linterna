//! What each widget draws inside its box, by the default theme metrics of the Clarifications: text from the
//! layout's text boxes, the toggle's box and mark, the progress bar's fill and an image's sprite.

use super::paint::{Painter, Px};
use super::{Scene, values};
use crate::layout::{RunKind, width_of};
use crate::{Style, WidgetState};
use game::Rgba;
use game::text::FontChain;
use game::widget::Role;

/// The theme's font chain at `px`.
pub(crate) fn font(p: &Painter, px: u16) -> Option<FontChain<'static>> {
    p.theme.font().chain(px)
}

/// Whole pixels from raw `Fx` units, rounded down.
pub(crate) fn whole(raw: i64) -> i32 {
    (raw.div_euclid(1 << 16)).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// `r` less `pad` (top, right, bottom, left).
pub(crate) fn inset(r: Px, pad: [i32; 4]) -> Px {
    let (w, h) = (
        (r[2] - pad[1] - pad[3]).max(0),
        (r[3] - pad[0] - pad[2]).max(0),
    );
    [r[0] + pad[3], r[1] + pad[0], w, h]
}

/// The colour called `name` in the scene's contrast, else `fallback`.
pub(crate) fn named(p: &Painter, scene: &Scene, name: &str, fallback: Rgba) -> Rgba {
    p.theme.color(name, scene.env.contrast).unwrap_or(fallback)
}

impl Scene<'_> {
    /// The widget's content box: its rectangle less its own padding and, for a leaf control, the theme's (as
    /// layout measures it).
    pub fn content(&self, p: &Painter, i: usize) -> Px {
        let w = &self.tree.widgets()[i];
        let leaf = !matches!(
            w.role,
            Role::Screen
                | Role::Modal
                | Role::Row
                | Role::Column
                | Role::Grid
                | Role::Stack
                | Role::Scroll
                | Role::List
        );
        let theme = if leaf {
            let normal = WidgetState::Normal;
            p.theme
                .style(w.role, w.class, normal, self.env.contrast)
                .padding
        } else {
            [0; 4]
        };
        let pad = std::array::from_fn(|k| i32::from(w.padding[k]) + i32::from(theme[k]));
        inset(self.rect(i), pad)
    }
}

/// Draws the content of the widget at `i` in `style`, inside its box.
pub(crate) fn content(p: &mut Painter, scene: &Scene, i: usize, style: &Style) {
    let w = &scene.tree.widgets()[i];
    let c = scene.content(p, i);
    match w.role {
        Role::Label => lines(p, scene, i, c, style.text, false),
        Role::Button => lines(p, scene, i, c, style.text, true),
        Role::Rich => rich(p, scene, i, c, style.text),
        Role::Image => {
            if let Some((sprite, frame)) = w.image {
                p.sprite(scene.rect(i), sprite, frame);
            }
        }
        Role::Toggle => {
            let edge = named(p, scene, "edge", style.text);
            let control = named(p, scene, "control", Rgba::new(0, 0, 0, 0));
            let mark = [c[0], c[1] + (c[3] - 32).max(0) / 2, 32, 32];
            p.fill(mark, control);
            p.border(mark, 2, edge);
            if w.value != 0 {
                p.fill([mark[0] + 8, mark[1] + 8, 16, 16], style.text);
            }
            lines(
                p,
                scene,
                i,
                [c[0] + 44, c[1], (c[2] - 44).max(0), c[3]],
                style.text,
                false,
            );
        }
        Role::Slider => values::slider(p, scene, i, c, style),
        Role::Slot => values::slot(p, scene, i, c, style),
        Role::TextField => values::field(p, scene, i, c, style),
        Role::Progress => {
            let r = inset(scene.rect(i), [i32::from(style.border_width); 4]);
            let part = (i64::from(r[2]) * i64::from(w.value.clamp(0, 1 << 16))) >> 16;
            let accent = named(p, scene, "accent", style.text);
            p.fill([r[0], r[1], part as i32, r[3]], accent);
        }
        _ => {}
    }
}

/// The widget's laid-out lines in `c`: from the top-left, or centred both ways.
pub(crate) fn lines(p: &mut Painter, scene: &Scene, i: usize, c: Px, color: Rgba, centred: bool) {
    let Some(text) = scene.layout.text(i) else {
        return;
    };
    let Some(font) = font(p, text.px) else {
        return;
    };
    let line = i64::from(font.line_height.raw());
    let tall = whole(line * text.lines.len() as i64 + (1 << 16) - 1);
    let top = if centred {
        c[1] + (c[3] - tall).max(0) / 2
    } else {
        c[1]
    };
    for (k, s) in text.lines.iter().enumerate() {
        let wide = whole(width_of(font, s));
        let x = if centred {
            c[0] + (c[2] - wide).max(0) / 2
        } else {
            c[0]
        };
        p.text(x, top + whole(line * k as i64), s, text.px, color);
    }
}

/// Rich text: each run on its line, text in its colour role, icons as squares as tall as the line, prompts as
/// their label in `small` text in a box.
fn rich(p: &mut Painter, scene: &Scene, i: usize, c: Px, color: Rgba) {
    let Some(text) = scene.layout.text(i) else {
        return;
    };
    let Some(body) = font(p, text.px) else {
        return;
    };
    let small_px = p.theme.text_px("small", scene.env.text_scale);
    let line = i64::from(body.line_height.raw());
    let tall = whole(line + (1 << 16) - 1);
    for run in &text.runs {
        let (x, y) = (
            c[0] + whole(run.x),
            c[1] + whole(line * i64::from(run.line)),
        );
        let wide = whole(run.w + (1 << 16) - 1);
        match &run.kind {
            RunKind::Text {
                text: s,
                color: role,
            } => {
                let tint = role.map_or(color, |r| named(p, scene, r, color));
                p.text(x, y, s, text.px, tint);
            }
            RunKind::Icon { sprite, frame } => p.sprite([x, y, wide, tall], *sprite, *frame),
            RunKind::Prompt { label } => {
                p.border([x, y, wide, tall], 1, color);
                let small = font(p, small_px).map_or(0, |f| f.line_height.raw());
                let down = whole((line - i64::from(small)).max(0) / 2);
                p.text(x + 8, y + down, label, small_px, color);
            }
        }
    }
}
