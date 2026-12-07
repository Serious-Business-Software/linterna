//! The tree's stable description: one line per widget.

use super::{Arg, Frame, Place, Role, Size, Span, TextRef, UiTree, Widget};
use std::fmt::Write;

fn role(r: Role) -> &'static str {
    use Role::*;
    match r {
        Screen => "screen",
        Modal => "modal",
        Row => "row",
        Column => "column",
        Grid => "grid",
        Stack => "stack",
        Scroll => "scroll",
        Label => "label",
        Rich => "rich",
        Image => "image",
        Button => "button",
        Toggle => "toggle",
        Slider => "slider",
        Progress => "progress",
        Tabs => "tabs",
        List => "list",
        Slot => "slot",
        TextField => "text_field",
        Spacer => "spacer",
    }
}

/// `t:key` with its arguments, or raw text quoted.
pub(crate) fn text_ref(r: &TextRef) -> String {
    match r {
        TextRef::Raw(s) => format!("{s:?}"),
        TextRef::Key { key, args } => {
            let mut out = format!("t:{key}");
            for (name, arg) in args {
                let _ = match arg {
                    Arg::Int(n) => write!(out, " {name}={n}"),
                    Arg::Text(s) => write!(out, " {name}={s:?}"),
                    Arg::Key(k) => write!(out, " {name}=t:{k}"),
                };
            }
            if args.is_empty() {
                out
            } else {
                format!("({out})")
            }
        }
    }
}

fn span(s: &Span) -> String {
    match s {
        Span::Text { text, color: None } => text_ref(text),
        Span::Text {
            text,
            color: Some(c),
        } => format!("{}@{c}", text_ref(text)),
        Span::Icon { sprite, frame } => format!("icon:{}/{frame}", sprite.name()),
        Span::Prompt(p) => format!("prompt:{p:?}").to_lowercase(),
    }
}

fn size(s: Size) -> String {
    match s {
        Size::Fit => "fit".into(),
        Size::Px(n) => format!("{n}px"),
        Size::Fill(n) => format!("fill{n}"),
        Size::Percent(n) => format!("{n}%"),
    }
}

fn place(p: &Place) -> String {
    let frame = match p.frame {
        Frame::Screen => "screen".to_string(),
        Frame::Safe => "safe".to_string(),
        Frame::World(at) => format!("world({:?},{:?})", at.chunk, at.local.map(|l| l.raw())),
    };
    let [x, y] = p.offset;
    format!("{frame}:{:?}{x:+}{y:+}", p.anchor).to_lowercase()
}

/// One widget: indentation by depth, the role, then only what differs from a new widget of that role.
fn line(out: &mut String, depth: usize, w: &Widget) {
    let _ = write!(out, "{:width$}{}", "", role(w.role), width = depth * 2);
    if let Some(id) = w.id {
        let _ = write!(out, " #{:08x}", id.0);
    }
    if let Some(p) = &w.place {
        let _ = write!(out, " at={}", place(p));
    }
    if let Some(l) = &w.label {
        let _ = write!(out, " {}", text_ref(l));
    }
    if !w.spans.is_empty() {
        let spans: Vec<String> = w.spans.iter().map(span).collect();
        let _ = write!(out, " [{}]", spans.join(", "));
    }
    let value = match w.role {
        Role::Toggle | Role::Tabs | Role::Progress => Some(w.value.to_string()),
        Role::Slider => w.range.map(|r| {
            let (min, max, step) = (r.min.raw(), r.max.raw(), r.step.raw());
            format!("{} in {min}..={max} step {step}", w.value)
        }),
        Role::Slot => Some(match w.slot {
            Some(c) => format!(
                "{}/{} x{} tags={:#x}",
                c.sprite.name(),
                c.frame,
                c.count,
                c.tags
            ),
            None => "empty".into(),
        }),
        Role::TextField => Some(format!(
            "{:?} max {}",
            w.text.as_deref().unwrap_or(""),
            w.max_bytes
        )),
        _ => None,
    };
    if let Some(v) = value {
        let _ = write!(out, " ={v}");
    }
    if w.role == Role::Scroll {
        let _ = write!(out, " {}", format!("{:?}", w.axis).to_lowercase());
    }
    if w.role == Role::Slot {
        let _ = write!(out, " accepts={:#x}", w.accepts);
    }
    if let Some((sprite, frame)) = w.image {
        let _ = write!(out, " image={}/{frame}", sprite.name());
    }
    let d = Widget::new(w.role);
    let flags = [
        (!w.enabled, "disabled"),
        (w.selected, "selected"),
        (w.alternate, "alternate"),
        (w.wrap, "wrap"),
    ];
    for (on, name) in flags {
        if on {
            let _ = write!(out, " {name}");
        }
    }
    if let Some(n) = w.order {
        let _ = write!(out, " order={n}");
    }
    for (dir, to) in ["up", "down", "left", "right"].iter().zip(w.nav) {
        if let Some(to) = to {
            let _ = write!(out, " {dir}=#{:08x}", to.0);
        }
    }
    if let Some(t) = &w.tooltip {
        let _ = write!(out, " tip={}", text_ref(t));
    }
    if let Some(c) = w.class {
        let _ = write!(out, " class={c}");
    }
    if w.width != d.width {
        let _ = write!(out, " width={}", size(w.width));
    }
    if w.height != d.height {
        let _ = write!(out, " height={}", size(w.height));
    }
    if w.columns > 0 {
        let _ = write!(out, " columns={}", w.columns);
    }
    let hints = [
        (w.min != d.min, format!("min={:?}", w.min)),
        (w.max != d.max, format!("max={:?}", w.max)),
        (w.padding != d.padding, format!("padding={:?}", w.padding)),
        (w.gap != d.gap, format!("gap={}", w.gap)),
        (
            w.justify != d.justify,
            format!("justify={:?}", w.justify).to_lowercase(),
        ),
        (
            w.align != d.align,
            format!("align={:?}", w.align).to_lowercase(),
        ),
        (w.max_lines != d.max_lines, format!("lines={}", w.max_lines)),
    ];
    for (on, text) in hints {
        if on {
            let _ = write!(out, " {text}");
        }
    }
    out.push('\n');
}

/// One line per widget in tree order, with nothing that depends on the platform.
pub(super) fn describe(tree: &UiTree) -> String {
    let mut out = String::new();
    let mut depth = Vec::with_capacity(tree.widgets().len());
    for w in tree.widgets() {
        let d = w.parent.map_or(0, |p| depth[p] + 1);
        depth.push(d);
        line(&mut out, d, w);
    }
    out
}
