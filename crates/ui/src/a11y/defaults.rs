//! Default semantic roles, localized fallback strings, names, values, numeric bounds, and actions
//! for every `game::widget::Role`.

use super::A11yAction;
use crate::{Layout, Strings, UiEnv, UiView};
use fixed::Fx;
use game::a11y::A11yRole;
use game::widget::{Role, SliderRange, Span, UiTree, Widget};
use game::{UiDir, WidgetId};
use locale::Args;

const FALLBACKS: &[(&str, &str)] = &[
    ("a11y.default.dialog", "Dialog"),
    ("a11y.default.button", "Button"),
    ("a11y.default.toggle", "Toggle"),
    ("a11y.default.slider", "Slider"),
    ("a11y.default.progress", "Progress"),
    ("a11y.default.tabs", "Tabs"),
    ("a11y.default.slot", "Slot"),
    ("a11y.default.empty_slot", "Empty slot"),
    ("a11y.default.text_field", "Text field"),
    ("a11y.default.element", "Element"),
    ("a11y.state.held", "Held"),
    ("a11y.dir.left", "{text} to your left"),
    ("a11y.dir.right", "{text} to your right"),
];

/// Default semantic role for `w`, honoring `w.a11y_role`. Returns `None` for omitted `Role::Spacer`.
pub fn default_role(w: &Widget) -> Option<A11yRole> {
    if let Some(role) = w.a11y_role {
        return Some(role);
    }
    Some(match w.role {
        Role::Screen => A11yRole::Region,
        Role::Modal => A11yRole::Dialog,
        Role::Row | Role::Column | Role::Stack => A11yRole::Group,
        Role::Grid => A11yRole::Grid,
        Role::Scroll => A11yRole::ScrollView,
        Role::List => A11yRole::List,
        Role::Label if matches!(w.class, Some("heading" | "title")) => A11yRole::Heading,
        Role::Label | Role::Rich => A11yRole::Label,
        Role::Image => A11yRole::Image,
        Role::Spacer => return None,
        Role::Button | Role::Element => A11yRole::Button,
        Role::Toggle => A11yRole::CheckBox,
        Role::Slider => A11yRole::Slider,
        Role::Progress => A11yRole::ProgressIndicator,
        Role::Tabs => A11yRole::TabList,
        Role::Slot => A11yRole::GridCell,
        Role::TextField => A11yRole::TextInput,
    })
}

/// Looks up one of the engine's `a11y.*` fallback keys without recording a `MissingKey` warning.
pub fn fallback_text(strings: &Strings, key: &str) -> String {
    if let Some(text) = strings.optional(key, &Args::new()) {
        return text;
    }
    FALLBACKS
        .iter()
        .find(|&&(k, _)| k == key)
        .map_or(key, |&(_, v)| v)
        .to_string()
}

#[allow(dead_code)]
pub(crate) fn valid_range(range: Option<SliderRange>) -> Option<SliderRange> {
    range.filter(|r| r.step.raw() > 0 && r.min.raw() <= r.max.raw())
}

#[allow(dead_code)]
pub(crate) fn fx_f64(raw: i32) -> f64 {
    f64::from(raw) / 65536.0
}

#[allow(dead_code)]
pub(crate) fn rich_text(w: &Widget, env: &UiEnv, strings: &Strings) -> String {
    let mut out = String::new();
    for span in &w.spans {
        match span {
            Span::Text { text, .. } => out.push_str(&strings.text(text)),
            Span::Prompt(ctrl) => out.push_str(&env.prompts.label(*ctrl, env.last_input)),
            Span::Icon { .. } => {}
        }
    }
    out
}

#[allow(dead_code)]
fn label_text(w: &Widget, idx: usize, layout: &Layout, strings: &Strings) -> String {
    if let Some(name) = &w.a11y_name {
        return strings.text(name);
    }
    layout
        .text(idx)
        .map(|tb| tb.lines.join(" "))
        .or_else(|| w.label.as_ref().map(|l| strings.text(l)))
        .unwrap_or_default()
}

#[allow(dead_code)]
fn modal_heading(
    tree: &UiTree,
    kids: &[Vec<usize>],
    root: usize,
    layout: &Layout,
    env: &UiEnv,
    strings: &Strings,
) -> Option<String> {
    let mut stack: Vec<usize> = kids[root].iter().rev().copied().collect();
    let mut first_label: Option<String> = None;
    let widgets = tree.widgets();
    while let Some(i) = stack.pop() {
        let w = &widgets[i];
        let text = match w.role {
            Role::Label => label_text(w, i, layout, strings),
            Role::Rich => rich_text(w, env, strings),
            _ => String::new(),
        };
        if !text.is_empty() {
            if w.role == Role::Label && matches!(w.class, Some("heading" | "title")) {
                return Some(text);
            }
            if first_label.is_none() {
                first_label = Some(text);
            }
        }
        stack.extend(kids[i].iter().rev().copied());
    }
    first_label
}

#[allow(dead_code, clippy::too_many_arguments)]
pub(crate) fn node_name(
    w: &Widget,
    idx: usize,
    tree: &UiTree,
    kids: &[Vec<usize>],
    layout: &Layout,
    env: &UiEnv,
    strings: &Strings,
) -> String {
    if let Some(name) = &w.a11y_name {
        return strings.text(name);
    }
    let tip = || {
        w.label
            .as_ref()
            .or(w.tooltip.as_ref())
            .map(|r| strings.text(r))
    };
    let fb = |k| fallback_text(strings, k);
    match w.role {
        Role::Screen
        | Role::Row
        | Role::Column
        | Role::Stack
        | Role::Grid
        | Role::Scroll
        | Role::List => w
            .label
            .as_ref()
            .map_or_else(String::new, |l| strings.text(l)),
        Role::Modal => tip()
            .or_else(|| modal_heading(tree, kids, idx, layout, env, strings))
            .unwrap_or_else(|| fb("a11y.default.dialog")),
        Role::Label => label_text(w, idx, layout, strings),
        Role::Rich => rich_text(w, env, strings),
        Role::Image => tip().unwrap_or_default(),
        Role::Spacer => String::new(),
        Role::Button => tip().unwrap_or_else(|| fb("a11y.default.button")),
        Role::Toggle => tip().unwrap_or_else(|| fb("a11y.default.toggle")),
        Role::Slider => tip().unwrap_or_else(|| fb("a11y.default.slider")),
        Role::Progress => tip().unwrap_or_else(|| fb("a11y.default.progress")),
        Role::Tabs => tip().unwrap_or_else(|| fb("a11y.default.tabs")),
        Role::Slot => tip().unwrap_or_else(|| {
            fb(if w.slot.is_some() {
                "a11y.default.slot"
            } else {
                "a11y.default.empty_slot"
            })
        }),
        Role::TextField => tip().unwrap_or_else(|| fb("a11y.default.text_field")),
        Role::Element => tip().unwrap_or_else(|| fb("a11y.default.element")),
    }
}

#[allow(dead_code)]
pub(crate) fn node_value(
    w: &Widget,
    view: &UiView,
    strings: &Strings,
) -> (Option<String>, [Option<f64>; 4]) {
    let custom = w.a11y_value.as_ref().map(|v| strings.text(v));
    let mut nums = [None; 4];
    let text = match w.role {
        Role::Slider => {
            if let Some(r) = valid_range(w.range) {
                let c = w.value.clamp(r.min.raw(), r.max.raw());
                nums = [c, r.min.raw(), r.max.raw(), r.step.raw()].map(|x| Some(fx_f64(x)));
            } else {
                nums[0] = Some(fx_f64(w.value));
            }
            Some(custom.unwrap_or_else(|| format!("{}", fx_f64(w.value))))
        }
        Role::Progress => {
            let pct = f64::from(w.value.clamp(0, Fx::ONE.raw())) * 100.0 / f64::from(Fx::ONE.raw());
            nums = [Some(pct), Some(0.0), Some(100.0), None];
            Some(custom.unwrap_or_else(|| format!("{}%", pct.round() as i32)))
        }
        Role::Slot => {
            custom.or_else(|| w.slot.filter(|s| s.count > 1).map(|s| s.count.to_string()))
        }
        Role::TextField => custom.or_else(|| match view.edit() {
            Some((id, buf, _)) if w.id == Some(id) => Some(buf.to_string()),
            _ => w.text.clone(),
        }),
        _ => custom,
    };
    (text, nums)
}

#[allow(dead_code)]
pub(crate) fn node_description(w: &Widget, held: bool, strings: &Strings) -> Option<String> {
    let mut desc = w
        .a11y_description
        .as_ref()
        .or(w.tooltip.as_ref())
        .map(|r| strings.text(r));
    if held {
        let tag = fallback_text(strings, "a11y.state.held");
        desc = Some(match desc {
            Some(s) if !s.is_empty() => format!("{s}; {tag}"),
            _ => tag,
        });
    }
    desc
}

#[allow(dead_code)]
pub(crate) fn node_actions(
    w: &Widget,
    disabled: bool,
    held_id: Option<WidgetId>,
    held_tags: u32,
    layout: &Layout,
) -> Vec<A11yAction> {
    use A11yAction::*;
    if disabled {
        return Vec::new();
    }
    match w.role {
        Role::Modal => vec![Dismiss],
        Role::Scroll | Role::List => match w.id.and_then(|id| layout.scrolled(id)) {
            Some([0, _, max]) if max > 0 => vec![Scroll(UiDir::Left), Scroll(UiDir::Right)],
            Some([_, _, max]) if max > 0 => vec![Scroll(UiDir::Up), Scroll(UiDir::Down)],
            _ => Vec::new(),
        },
        Role::Button | Role::Element if w.alternate => vec![Focus, Activate, Alternate],
        Role::Button | Role::Element => vec![Focus, Activate],
        Role::Toggle => vec![Focus, Activate, SetValue(i32::from(w.value == 0))],
        Role::Slider if valid_range(w.range).is_some() => {
            vec![Focus, Increment, Decrement, SetValue(w.value)]
        }
        Role::Slider => vec![Focus],
        Role::Tabs if w.tabs > 0 => vec![Increment, Decrement, SetValue(w.value)],
        Role::Slot => {
            let mut acts = vec![Focus];
            let is_held = w.id.is_some() && w.id == held_id;
            if is_held {
                acts.push(Dismiss);
            } else if (held_id.is_none() && w.slot.is_some())
                || (held_id.is_some() && w.accepts & held_tags != 0)
            {
                acts.push(Activate);
            }
            if w.alternate && w.slot.is_some() {
                acts.push(Alternate);
            }
            acts
        }
        Role::TextField => vec![Focus, Activate, SetText(String::new())],
        _ => Vec::new(),
    }
}
