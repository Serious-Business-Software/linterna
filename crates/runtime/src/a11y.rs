//! Native AccessKit bridge converting `ui::a11y::A11yTree` into `accesskit::TreeUpdate` and mapping
//! `accesskit::ActionRequest` back into `A11yAction`.

mod bridge;

pub use bridge::Bridge;

/// `(offset, scale)` mapping virtual screen pixels to physical drawable pixels.
pub type BoundsTransform = ([f64; 2], [f64; 2]);

#[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
mod convert {
    use super::BoundsTransform;
    use accesskit::{
        Action, ActionData, ActionRequest, Live, Node, NodeId, Rect, Role, Toggled, TreeId,
        TreeInfo, TreeUpdate,
    };
    use game::UiDir;
    use game::a11y::{A11yRole, Politeness};
    use std::collections::BTreeSet;
    use ui::UiRect;
    use ui::a11y::{A11yAction, A11yId, A11yNode, A11yTree};

    fn map_role(role: A11yRole) -> Role {
        use A11yRole as A;
        match role {
            A::Window => Role::Window,
            A::Dialog => Role::Dialog,
            A::Group => Role::Group,
            A::Region => Role::Region,
            A::List => Role::List,
            A::ListItem => Role::ListItem,
            A::ScrollView => Role::ScrollView,
            A::Label => Role::Label,
            A::Heading => Role::Heading,
            A::Image => Role::Image,
            A::Button => Role::Button,
            A::CheckBox => Role::CheckBox,
            A::Slider => Role::Slider,
            A::ProgressIndicator => Role::ProgressIndicator,
            A::TabList => Role::TabList,
            A::Tab => Role::Tab,
            A::Grid => Role::Grid,
            A::GridCell => Role::GridCell,
            A::TextInput => Role::TextInput,
            A::Status => Role::Status,
            A::Alert => Role::Alert,
            A::Generic => Role::GenericContainer,
        }
    }

    fn scale_rect(r: UiRect, (off, scale): BoundsTransform) -> Rect {
        let [x, y, w, h] = [r.x, r.y, r.w, r.h].map(|v| f64::from(v.0) / 65536.0);
        Rect {
            x0: x * scale[0] + off[0],
            y0: y * scale[1] + off[1],
            x1: (x + w) * scale[0] + off[0],
            y1: (y + h) * scale[1] + off[1],
        }
    }

    fn convert_node(n: &A11yNode, xform: BoundsTransform) -> Node {
        let mut out = Node::new(map_role(n.role));
        if !n.name.is_empty() {
            out.set_label(n.name.clone());
        }
        if let Some(v) = &n.value {
            out.set_value(v.clone());
        }
        if let Some(v) = n.numeric_value {
            out.set_numeric_value(v);
        }
        if let Some(v) = n.numeric_min {
            out.set_min_numeric_value(v);
        }
        if let Some(v) = n.numeric_max {
            out.set_max_numeric_value(v);
        }
        if let Some(v) = n.numeric_step {
            out.set_numeric_value_step(v);
        }
        if let Some(d) = &n.description {
            out.set_description(d.clone());
        }
        if let Some(b) = n.bounds {
            out.set_bounds(scale_rect(b, xform));
        }
        if n.state.disabled {
            out.set_disabled();
        }
        if let Some(c) = n.state.checked {
            out.set_toggled(if c { Toggled::True } else { Toggled::False });
        }
        if n.state.selected {
            out.set_selected(true);
        }
        if let Some(e) = n.state.expanded {
            out.set_expanded(e);
        }
        if n.state.modal {
            out.set_modal();
        }
        if n.state.read_only {
            out.set_read_only();
        }
        if let Some(live) = n.live {
            out.set_live(match live {
                Politeness::Polite => Live::Polite,
                Politeness::Assertive => Live::Assertive,
            });
        }
        for act in &n.actions {
            out.add_action(match act {
                A11yAction::Focus => Action::Focus,
                A11yAction::Activate | A11yAction::SelectTab(_) => Action::Click,
                A11yAction::Alternate => Action::ShowContextMenu,
                A11yAction::Increment => Action::Increment,
                A11yAction::Decrement => Action::Decrement,
                A11yAction::SetValue(_) | A11yAction::SetText(_) => Action::SetValue,
                A11yAction::Scroll(UiDir::Up) => Action::ScrollUp,
                A11yAction::Scroll(UiDir::Down) => Action::ScrollDown,
                A11yAction::Scroll(UiDir::Left) => Action::ScrollLeft,
                A11yAction::Scroll(UiDir::Right) => Action::ScrollRight,
                A11yAction::ScrollIntoView => Action::ScrollIntoView,
                A11yAction::Dismiss => Action::Collapse,
            });
        }
        out.set_children(n.children.iter().map(|c| NodeId(c.0)).collect::<Vec<_>>());
        out
    }

    /// Minimal empty-tree update with a single `Window` root at `A11yId::ROOT`.
    pub fn minimal_tree_update() -> TreeUpdate {
        let root = NodeId(A11yId::ROOT.0);
        TreeUpdate {
            nodes: vec![(root, Node::new(Role::Window))],
            tree: Some(TreeInfo::new(root)),
            tree_id: TreeId::ROOT,
            focus: root,
        }
    }

    /// Converts a semantic tree into a validated full `accesskit::TreeUpdate`.
    /// Missing root falls back to [`minimal_tree_update`]; missing focus falls back to `tree.root`.
    pub fn to_tree_update(tree: &A11yTree, xform: BoundsTransform) -> TreeUpdate {
        if tree.nodes.is_empty() || tree.node(tree.root).is_none() {
            return minimal_tree_update();
        }
        let mut seen = BTreeSet::new();
        let mut nodes = Vec::with_capacity(tree.nodes.len());
        for n in &tree.nodes {
            if seen.insert(n.id) {
                nodes.push((NodeId(n.id.0), convert_node(n, xform)));
            }
        }
        let focus = if seen.contains(&tree.focus) {
            tree.focus
        } else {
            tree.root
        };
        TreeUpdate {
            nodes,
            tree: Some(TreeInfo::new(NodeId(tree.root.0))),
            tree_id: TreeId::ROOT,
            focus: NodeId(focus.0),
        }
    }

    /// Maps an `accesskit::ActionRequest` targeting `node` back into an `A11yAction`.
    pub fn map_action_request(req: &ActionRequest, node: &A11yNode) -> Option<A11yAction> {
        Some(match req.action {
            Action::Focus => A11yAction::Focus,
            Action::Click => node
                .tab_index
                .map_or(A11yAction::Activate, A11yAction::SelectTab),
            Action::ShowContextMenu => A11yAction::Alternate,
            Action::Increment => A11yAction::Increment,
            Action::Decrement => A11yAction::Decrement,
            Action::SetValue => match &req.data {
                Some(ActionData::NumericValue(v)) if v.is_finite() => A11yAction::SetValue(
                    (*v * 65536.0)
                        .round()
                        .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32,
                ),
                Some(ActionData::Value(s)) => A11yAction::SetText(s.to_string()),
                _ => return None,
            },
            Action::ScrollUp => A11yAction::Scroll(UiDir::Up),
            Action::ScrollDown => A11yAction::Scroll(UiDir::Down),
            Action::ScrollLeft => A11yAction::Scroll(UiDir::Left),
            Action::ScrollRight => A11yAction::Scroll(UiDir::Right),
            Action::ScrollIntoView => A11yAction::ScrollIntoView,
            Action::Collapse => A11yAction::Dismiss,
            _ => return None,
        })
    }
}

#[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
pub use convert::{map_action_request, minimal_tree_update, to_tree_update};
