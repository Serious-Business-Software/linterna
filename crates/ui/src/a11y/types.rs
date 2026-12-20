//! Core semantic tree types (`A11yId`, `A11yNode`, `A11yTree`, `LiveEntry`) and stable text snapshots.

use crate::UiRect;
use game::a11y::{A11yRole, Politeness, SoundSide};
use game::{UiDir, WidgetId};
use std::fmt::Write;

const ID_MASK: u64 = 0x0000_FFFF_FFFF_FFFF;
const TAG_WIDGET: u64 = 1 << 48;
const TAG_UNNAMED: u64 = 2 << 48;
const TAG_TAB: u64 = 3 << 48;
const TAG_ANNOUNCEMENT: u64 = 4 << 48;
const FNV_OFFSET: u64 = 0xCBF2_9CE4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01B3;

/// Stable non-zero accessibility node identifier, namespaced so collisions across kinds cannot happen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct A11yId(pub u64);

impl A11yId {
    pub const ROOT: A11yId = A11yId(1);

    pub const fn widget(id: WidgetId) -> A11yId {
        A11yId(TAG_WIDGET | id.0 as u64)
    }

    /// Path-based id for unnamed containers/labels using FNV-1a 64 over `(parent, role, raw_ordinal)`.
    /// Stable when conditional panels or hidden siblings change elsewhere in the tree.
    pub const fn unnamed(parent: A11yId, role: u8, ordinal: u32) -> A11yId {
        let mut h = FNV_OFFSET;
        let pb = parent.0.to_le_bytes();
        let mut i = 0;
        while i < 8 {
            h ^= pb[i] as u64;
            h = h.wrapping_mul(FNV_PRIME);
            i += 1;
        }
        h ^= role as u64;
        h = h.wrapping_mul(FNV_PRIME);
        let ob = ordinal.to_le_bytes();
        let mut j = 0;
        while j < 4 {
            h ^= ob[j] as u64;
            h = h.wrapping_mul(FNV_PRIME);
            j += 1;
        }
        A11yId(TAG_UNNAMED | (h & ID_MASK))
    }

    /// Next probe id inside the unnamed namespace when resolving a rare hash collision.
    pub const fn next_unnamed(self) -> A11yId {
        A11yId(TAG_UNNAMED | ((self.0.wrapping_add(1)) & ID_MASK))
    }

    pub const fn tab(tabs: WidgetId, index: u16) -> A11yId {
        A11yId(TAG_TAB | ((tabs.0 as u64) << 16) | (index as u64))
    }

    pub const fn announcement(seq: u64) -> A11yId {
        A11yId(TAG_ANNOUNCEMENT | (seq & ID_MASK))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct A11yState {
    pub focused: bool,
    pub disabled: bool,
    pub checked: Option<bool>,
    pub selected: bool,
    pub expanded: Option<bool>,
    pub modal: bool,
    pub held: bool,
    pub read_only: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum A11yAction {
    Focus,
    Activate,
    Alternate,
    Increment,
    Decrement,
    /// Raw Q16.16 `Fx` value for sliders, `0`/`1` for toggles, index for tabs.
    SetValue(i32),
    SetText(String),
    SelectTab(u16),
    Scroll(UiDir),
    ScrollIntoView,
    Dismiss,
}

impl A11yAction {
    pub fn label(&self) -> &'static str {
        match self {
            A11yAction::Focus => "focus",
            A11yAction::Activate => "activate",
            A11yAction::Alternate => "alternate",
            A11yAction::Increment => "increment",
            A11yAction::Decrement => "decrement",
            A11yAction::SetValue(_) => "set_value",
            A11yAction::SetText(_) => "set_text",
            A11yAction::SelectTab(_) => "select_tab",
            A11yAction::Scroll(_) => "scroll",
            A11yAction::ScrollIntoView => "scroll_into_view",
            A11yAction::Dismiss => "dismiss",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct A11yNode {
    pub id: A11yId,
    pub widget: Option<WidgetId>,
    /// Set to `Some(idx)` on `A11yRole::Tab` child nodes so focus/click know which tab index was targeted.
    pub tab_index: Option<u16>,
    pub role: A11yRole,
    pub name: String,
    pub value: Option<String>,
    pub numeric_value: Option<f64>,
    pub numeric_min: Option<f64>,
    pub numeric_max: Option<f64>,
    pub numeric_step: Option<f64>,
    pub description: Option<String>,
    pub bounds: Option<UiRect>,
    pub clip: Option<UiRect>,
    pub state: A11yState,
    pub actions: Vec<A11yAction>,
    pub children: Vec<A11yId>,
    pub live: Option<Politeness>,
}

/// One active announcement exposed as a live node in [`A11yTree`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveEntry {
    pub id: A11yId,
    pub event: String,
    pub text: String,
    pub side: Option<SoundSide>,
    pub politeness: Politeness,
    pub remaining_ms: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct A11yTree {
    pub root: A11yId,
    pub focus: A11yId,
    pub locale: String,
    pub direction: locale::Direction,
    pub nodes: Vec<A11yNode>,
    pub focus_order: Vec<A11yId>,
}

pub fn role_name(role: A11yRole) -> &'static str {
    use A11yRole::*;
    match role {
        Window => "window",
        Dialog => "dialog",
        Group => "group",
        Region => "region",
        List => "list",
        ListItem => "list_item",
        ScrollView => "scroll_view",
        Label => "label",
        Heading => "heading",
        Image => "image",
        Button => "button",
        CheckBox => "checkbox",
        Slider => "slider",
        ProgressIndicator => "progress",
        TabList => "tab_list",
        Tab => "tab",
        Grid => "grid",
        GridCell => "grid_cell",
        TextInput => "text_input",
        Status => "status",
        Alert => "alert",
        Generic => "generic",
    }
}

impl A11yTree {
    pub fn node(&self, id: A11yId) -> Option<&A11yNode> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn focus_order(&self) -> &[A11yId] {
        &self.focus_order
    }

    /// Stable indented text snapshot for headless conformance tests.
    pub fn describe(&self) -> String {
        let dir = match self.direction {
            locale::Direction::Ltr => "ltr",
            locale::Direction::Rtl => "rtl",
        };
        let mut out = format!(
            "locale={} dir={} focus=#{:016x}\n",
            self.locale, dir, self.focus.0
        );
        self.describe_node(&mut out, self.root, 0);
        out
    }

    fn describe_node(&self, out: &mut String, id: A11yId, depth: usize) {
        let Some(n) = self.node(id) else {
            return;
        };
        let _ = write!(
            out,
            "{:w$}{} #{:016x}",
            "",
            role_name(n.role),
            n.id.0,
            w = depth * 2
        );
        if !n.name.is_empty() {
            let _ = write!(out, " {:?}", n.name);
        }
        if let Some(v) = &n.value {
            let _ = write!(out, " val={v:?}");
        }
        if let Some(nv) = n.numeric_value {
            let _ = write!(out, " num={nv}");
        }
        if let Some(d) = &n.description {
            let _ = write!(out, " desc={d:?}");
        }
        if let Some(b) = n.bounds {
            let [x, y, w, h] = b.to_px();
            let _ = write!(out, " [{x},{y} {w}x{h}]");
        }
        let s = n.state;
        for (on, flag) in [
            (s.focused, "focused"),
            (s.disabled, "disabled"),
            (s.selected, "selected"),
            (s.modal, "modal"),
            (s.held, "held"),
            (s.read_only, "read_only"),
        ] {
            if on {
                let _ = write!(out, " {flag}");
            }
        }
        if let Some(c) = s.checked {
            let _ = write!(out, " checked={c}");
        }
        if let Some(e) = s.expanded {
            let _ = write!(out, " expanded={e}");
        }
        if let Some(live) = n.live {
            let p = match live {
                Politeness::Polite => "polite",
                Politeness::Assertive => "assertive",
            };
            let _ = write!(out, " live={p}");
        }
        if !n.actions.is_empty() {
            let acts: Vec<&str> = n.actions.iter().map(A11yAction::label).collect();
            let _ = write!(out, " actions=[{}]", acts.join(","));
        }
        out.push('\n');
        for &child in &n.children {
            self.describe_node(out, child, depth + 1);
        }
    }
}
