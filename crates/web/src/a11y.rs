//! Pure-Rust DOM/ARIA mirror diff planner, dual live-region tracker, and DOM event translator.
//! Tested headlessly on the host; `a11y_dom` applies [`AriaOp`]s on `wasm32`.

use game::a11y::{A11yRole, Politeness};
use std::collections::BTreeMap;
use ui::a11y::{A11yAction, A11yId, A11yNode, A11yTree};

/// Reserved DOM ids for the polite (`role="status"`) and assertive (`role="alert"`) live regions.
pub const LIVE_POLITE_ID: A11yId = A11yId((5 << 48) | 1);
pub const LIVE_ASSERTIVE_ID: A11yId = A11yId((5 << 48) | 2);

/// HTML tag emitted for a mirrored semantic node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MirrorTag {
    Div,
    Button,
    InputCheckbox,
    InputRange,
    InputText,
}

/// Desired DOM description for one non-live semantic node.
#[derive(Clone, Debug, PartialEq)]
pub struct MirrorSpec {
    pub id: A11yId,
    pub tag: MirrorTag,
    pub parent: Option<A11yId>,
    pub role: Option<&'static str>,
    pub text: String,
    pub attrs: Vec<(&'static str, String)>,
    pub rect: Option<[f64; 4]>,
}

/// Minimal DOM mutation emitted by [`AriaMirror::diff`].
#[derive(Clone, Debug, PartialEq)]
pub enum AriaOp {
    SetRootMeta {
        lang: String,
        dir: &'static str,
    },
    Create(MirrorSpec),
    Update(MirrorSpec),
    Remove(A11yId),
    Focus(A11yId),
    AddLive {
        region: Politeness,
        id: A11yId,
        text: String,
    },
    RemoveLive {
        region: Politeness,
        id: A11yId,
    },
}

/// Tracks previously emitted mirror nodes and live-region `<p>` entries to produce minimal diffs.
#[derive(Clone, Debug, Default)]
pub struct AriaMirror {
    nodes: BTreeMap<A11yId, MirrorSpec>,
    live: [BTreeMap<A11yId, String>; 2],
    last_focus: Option<A11yId>,
    last_lang: String,
    last_dir: &'static str,
}

fn region_idx(p: Politeness) -> usize {
    usize::from(p == Politeness::Assertive)
}

impl AriaMirror {
    pub fn new() -> Self {
        Self::default()
    }

    /// Computes minimal DOM operations transforming the mirror to match `tree`.
    /// `css_rect` is `[left, top, width, height]` of `<canvas>` in CSS pixels.
    pub fn diff(&mut self, tree: &A11yTree, css: [f64; 4], virt: [u16; 2]) -> Vec<AriaOp> {
        let mut ops = Vec::new();
        let dir = tree.direction.as_str();
        if self.last_lang != tree.locale || self.last_dir != dir {
            (self.last_lang, self.last_dir) = (tree.locale.clone(), dir);
            ops.push(AriaOp::SetRootMeta {
                lang: self.last_lang.clone(),
                dir,
            });
        }
        let mut parents = BTreeMap::new();
        for n in &tree.nodes {
            parents.extend(n.children.iter().map(|&c| (c, n.id)));
        }
        let mut next_nodes = BTreeMap::new();
        let mut next_live: [BTreeMap<A11yId, String>; 2] = Default::default();
        for n in &tree.nodes {
            if let Some(region) = n.live {
                next_live[region_idx(region)].insert(n.id, n.name.clone());
            } else {
                next_nodes.insert(n.id, build_spec(n, parents.get(&n.id).copied(), css, virt));
            }
        }
        for &id in self.nodes.keys() {
            if !next_nodes.contains_key(&id) {
                ops.push(AriaOp::Remove(id));
            }
        }
        for (id, spec) in &next_nodes {
            match self.nodes.get(id) {
                None => ops.push(AriaOp::Create(spec.clone())),
                Some(prev) if prev != spec => ops.push(AriaOp::Update(spec.clone())),
                Some(_) => {}
            }
        }
        for (i, &region) in [Politeness::Polite, Politeness::Assertive]
            .iter()
            .enumerate()
        {
            for &id in self.live[i].keys() {
                if !next_live[i].contains_key(&id) {
                    ops.push(AriaOp::RemoveLive { region, id });
                }
            }
            for (&id, text) in &next_live[i] {
                if !self.live[i].contains_key(&id) {
                    ops.push(AriaOp::AddLive {
                        region,
                        id,
                        text: text.clone(),
                    });
                }
            }
        }
        if let (Some(id), true) = (Some(tree.focus), next_nodes.contains_key(&tree.focus)) {
            if self.last_focus != Some(id) {
                self.last_focus = Some(id);
                ops.push(AriaOp::Focus(id));
            }
        } else {
            self.last_focus = None;
        }
        (self.nodes, self.live) = (next_nodes, next_live);
        ops
    }

    /// Removes every tracked node and live-region `<p>` entry (used when turning the mirror off).
    pub fn clear(&mut self) -> Vec<AriaOp> {
        let mut ops = Vec::new();
        for (i, n) in &[(0, Politeness::Polite), (1, Politeness::Assertive)] {
            ops.extend(
                self.live[*i]
                    .keys()
                    .map(|&id| AriaOp::RemoveLive { region: *n, id }),
            );
        }
        ops.extend(self.nodes.keys().map(|&id| AriaOp::Remove(id)));
        *self = Self::default();
        ops
    }
}

fn tag_and_role(role: A11yRole) -> (MirrorTag, Option<&'static str>) {
    use A11yRole as R;
    match role {
        R::Button => (MirrorTag::Button, None),
        R::CheckBox => (MirrorTag::InputCheckbox, None),
        R::Slider => (MirrorTag::InputRange, None),
        R::TextInput => (MirrorTag::InputText, None),
        R::Window => (MirrorTag::Div, Some("application")),
        R::Dialog => (MirrorTag::Div, Some("dialog")),
        R::Group => (MirrorTag::Div, Some("group")),
        R::Region | R::ScrollView => (MirrorTag::Div, Some("region")),
        R::List => (MirrorTag::Div, Some("list")),
        R::ListItem => (MirrorTag::Div, Some("listitem")),
        R::Label | R::Generic => (MirrorTag::Div, None),
        R::Heading => (MirrorTag::Div, Some("heading")),
        R::Image => (MirrorTag::Div, Some("img")),
        R::ProgressIndicator => (MirrorTag::Div, Some("progressbar")),
        R::TabList => (MirrorTag::Div, Some("tablist")),
        R::Tab => (MirrorTag::Div, Some("tab")),
        R::Grid => (MirrorTag::Div, Some("grid")),
        R::GridCell => (MirrorTag::Div, Some("gridcell")),
        R::Status => (MirrorTag::Div, Some("status")),
        R::Alert => (MirrorTag::Div, Some("alert")),
    }
}

fn build_spec(n: &A11yNode, parent: Option<A11yId>, css: [f64; 4], virt: [u16; 2]) -> MirrorSpec {
    let (tag, role) = tag_and_role(n.role);
    let mut attrs = Vec::new();
    for (on, k, v) in [
        (!n.name.is_empty(), "aria-label", n.name.as_str()),
        (n.state.modal, "aria-modal", "true"),
        (n.state.disabled, "aria-disabled", "true"),
        (n.state.disabled && tag != MirrorTag::Div, "disabled", ""),
        (n.state.selected, "aria-selected", "true"),
        (n.state.read_only, "aria-readonly", "true"),
        (!n.actions.is_empty() && !n.state.disabled, "tabindex", "-1"),
    ] {
        if on {
            attrs.push((k, v.to_string()));
        }
    }
    for (k, v) in [
        ("aria-description", n.description.as_deref()),
        (
            "aria-checked",
            n.state.checked.map(|c| if c { "true" } else { "false" }),
        ),
        (
            "aria-expanded",
            n.state.expanded.map(|e| if e { "true" } else { "false" }),
        ),
        ("value", n.value.as_deref()),
    ] {
        if let Some(s) = v {
            attrs.push((k, s.to_string()));
        }
    }
    for (k, v) in [
        ("aria-valuenow", n.numeric_value),
        ("aria-valuemin", n.numeric_min),
        ("aria-valuemax", n.numeric_max),
        ("step", n.numeric_step),
    ] {
        if let Some(num) = v {
            attrs.push((k, num.to_string()));
        }
    }
    let text = if matches!(
        n.role,
        A11yRole::Button | A11yRole::Heading | A11yRole::Label | A11yRole::Tab
    ) {
        n.name.clone()
    } else {
        String::new()
    };
    MirrorSpec {
        id: n.id,
        tag,
        parent,
        role,
        text,
        attrs,
        rect: n.bounds.map(|r| {
            let [sx, sy] = [
                css[2] / f64::from(virt[0].max(1)),
                css[3] / f64::from(virt[1].max(1)),
            ];
            let [x, y, w, h] = [r.x, r.y, r.w, r.h].map(|v| f64::from(v.0) / 65536.0);
            [css[0] + x * sx, css[1] + y * sy, w * sx, h * sy]
        }),
    }
}

/// Platform-independent DOM event routed from `a11y_dom` into `translate_dom_event`.
#[derive(Clone, Debug, PartialEq)]
pub enum DomEvent {
    Focus,
    Click,
    ContextMenu,
    Input { text: String, composing: bool },
    RangeChange { value: f64 },
    CheckboxChange { checked: bool },
    Key { key: &'static str, composing: bool },
}

/// Maps a DOM event on `node` into an `A11yAction`, ignoring IME composition events.
pub fn translate_dom_event(node: &A11yNode, event: &DomEvent) -> Option<A11yAction> {
    let activate = || {
        node.tab_index
            .map_or(A11yAction::Activate, A11yAction::SelectTab)
    };
    match event {
        DomEvent::Focus => Some(A11yAction::Focus),
        DomEvent::Click => Some(activate()),
        DomEvent::ContextMenu => Some(A11yAction::Alternate),
        DomEvent::Input {
            text,
            composing: false,
        } if node.role == A11yRole::TextInput => Some(A11yAction::SetText(text.clone())),
        DomEvent::RangeChange { value } if value.is_finite() => Some(A11yAction::SetValue(
            (*value * 65536.0)
                .round()
                .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32,
        )),
        DomEvent::CheckboxChange { checked } => Some(A11yAction::SetValue(i32::from(*checked))),
        DomEvent::Key {
            key,
            composing: false,
        } => match *key {
            "Escape" => Some(A11yAction::Dismiss),
            "Enter" | "Space" => Some(activate()),
            "ArrowUp" | "ArrowRight" => Some(A11yAction::Increment),
            "ArrowDown" | "ArrowLeft" => Some(A11yAction::Decrement),
            _ => None,
        },
        _ => None,
    }
}
