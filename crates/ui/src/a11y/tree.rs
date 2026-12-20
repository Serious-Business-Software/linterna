//! Builds [`A11yTree`] from a declared `UiTree`, its `Layout`, `UiEnv`, `Strings`, `UiView`,
//! optional presentation tab focus, and active live announcement entries.

use super::defaults::{default_role, node_actions, node_description, node_name, node_value};
use super::{A11yAction, A11yId, A11yNode, A11yState, A11yTree, LiveEntry};
use crate::{Layout, Strings, UiEnv, UiRect, UiView};
use game::WidgetId;
use game::a11y::{A11yRole, Politeness};
use game::widget::{Role, Span, UiTree, Widget};
use std::collections::{BTreeMap, BTreeSet};

fn plain(id: A11yId, role: A11yRole, name: String) -> A11yNode {
    A11yNode {
        id,
        widget: None,
        tab_index: None,
        role,
        name,
        value: None,
        numeric_value: None,
        numeric_min: None,
        numeric_max: None,
        numeric_step: None,
        description: None,
        bounds: None,
        clip: None,
        state: A11yState::default(),
        actions: Vec::new(),
        children: Vec::new(),
        live: None,
    }
}

struct Cx<'a> {
    tree: &'a UiTree,
    layout: &'a Layout,
    env: &'a UiEnv,
    strings: &'a Strings<'a>,
    view: &'a UiView,
    kids: Vec<Vec<usize>>,
    scope: Option<usize>,
    focus_w: Option<WidgetId>,
    tab_focus: Option<(WidgetId, u16)>,
    held: (Option<WidgetId>, u32),
    used: BTreeSet<A11yId>,
    nodes: Vec<A11yNode>,
    focus_node: A11yId,
    keep_f: Vec<bool>,
}

impl Cx<'_> {
    fn alloc(&mut self, w: &Widget, parent: A11yId, ord: u32) -> A11yId {
        let mut id = w.id.map_or_else(
            || A11yId::unnamed(parent, w.role as u8, ord),
            A11yId::widget,
        );
        while !self.used.insert(id) {
            id = id.next_unnamed();
        }
        id
    }

    fn enabled(&self, mut i: usize) -> bool {
        let ws = self.tree.widgets();
        while ws[i].enabled {
            let Some(p) = ws[i].parent else { return true };
            i = p;
        }
        false
    }

    fn visit(&mut self, i: usize, parent: A11yId, ord: u32) -> Option<A11yId> {
        let w = &self.tree.widgets()[i];
        let role = default_role(w)?;
        let keep =
            self.scope == Some(i) || (w.id.is_some() && w.id == self.focus_w) || self.keep_f[i];
        let blank_img = w.role == Role::Image
            && w.a11y_name.is_none()
            && (w.label.is_none() && w.tooltip.is_none());
        if (w.a11y_hidden && !keep) || blank_img {
            return None;
        }
        let id = self.alloc(w, parent, ord);
        let dis = !self.enabled(i);
        let held = w.id.is_some() && w.id == self.held.0;
        let (t, l, e, s) = (self.tree, self.layout, self.env, self.strings);
        let name = node_name(w, i, t, &self.kids, l, e, s);
        let (value, [nv, nmin, nmax, nstep]) = node_value(w, self.view, s);
        let is_tabs = w.role == Role::Tabs;
        let focused = !(is_tabs && w.tabs > 0) && w.id.is_some() && w.id == self.focus_w;
        if focused {
            self.focus_node = id;
        }
        let mut n = plain(id, role, name);
        (n.widget, n.value, n.clip) = (w.id, value, l.clip(i));
        (n.numeric_value, n.numeric_min) = (nv, nmin);
        (n.numeric_max, n.numeric_step) = (nmax, nstep);
        n.description = node_description(w, held, s);
        n.bounds = (!l.is_unprojected(i)).then(|| l.rect_at(i));
        n.state = A11yState {
            focused,
            disabled: dis,
            checked: (w.role == Role::Toggle).then_some(w.value != 0),
            selected: w.selected,
            expanded: w.expanded,
            modal: w.role == Role::Modal,
            held,
            read_only: w.role == Role::Progress,
        };
        n.actions = node_actions(w, dis, self.held.0, self.held.1, self.layout);
        if is_tabs {
            self.tabs(w, i, dis, &mut n.children);
        } else {
            for (k, ci) in self.kids[i].clone().into_iter().enumerate() {
                n.children.extend(self.visit(ci, id, k as u32));
            }
        }
        self.nodes.push(n);
        Some(id)
    }

    fn tabs(&mut self, w: &Widget, i: usize, dis: bool, out: &mut Vec<A11yId>) {
        let Some(tid) = w.id else { return };
        let foc = (self.focus_w == Some(tid)).then_some(()).and_then(|()| {
            let tf = self.tab_focus.filter(|&(t, k)| t == tid && k < w.tabs);
            tf.map(|(_, k)| k)
                .or((w.value >= 0 && (w.value as u16) < w.tabs).then_some(w.value as u16))
        });
        let rects = self.layout.tab_rects(tid).unwrap_or(&[]);
        let tb = self.layout.text(i);
        for k in 0..w.tabs {
            let id = A11yId::tab(tid, k);
            if !self.used.insert(id) {
                continue;
            }
            let span_text = w.spans.get(usize::from(k)).and_then(|sp| match sp {
                Span::Text { text, .. } => Some(self.strings.text(text)),
                _ => None,
            });
            let name = tb
                .and_then(|t| t.lines.get(usize::from(k)).cloned())
                .or(span_text)
                .unwrap_or_default();
            if foc == Some(k) {
                self.focus_node = id;
            }
            let mut n = plain(id, A11yRole::Tab, name);
            (n.widget, n.tab_index, n.bounds) =
                (Some(tid), Some(k), rects.get(k as usize).copied());
            n.clip = self.layout.clip(i);
            (n.state.focused, n.state.disabled) = (foc == Some(k), dis);
            n.state.selected = w.value >= 0 && i32::from(k) == w.value;
            if !dis {
                n.actions = vec![A11yAction::Focus, A11yAction::SelectTab(k)];
            }
            self.nodes.push(n);
            out.push(id);
        }
    }
}

impl A11yTree {
    /// Builds the semantic accessibility tree from `tree` and presentation state.
    pub fn build(
        tree: &UiTree,
        layout: &Layout,
        env: &UiEnv,
        strings: &Strings,
        view: &UiView,
        tab_focus: Option<(WidgetId, u16)>,
        live: &[LiveEntry],
    ) -> A11yTree {
        let ws = tree.widgets();
        let mut kids = vec![Vec::new(); ws.len()];
        for (i, w) in ws.iter().enumerate() {
            if let Some(p) = w.parent {
                kids[p].push(i);
            }
        }
        let scope = tree.scope().and_then(|id| tree.index(id));
        let fw = tree.focus_order();
        let fset: BTreeSet<WidgetId> = fw.iter().copied().collect();
        let mut keep_f = vec![false; ws.len()];
        for &wid in &fset {
            let mut cur = tree.index(wid);
            while let Some(c) = cur {
                if std::mem::replace(&mut keep_f[c], true) {
                    break;
                }
                cur = ws[c].parent;
            }
        }
        let held_id = tree.held();
        let tags = held_id
            .and_then(|id| tree.get(id))
            .and_then(|w| w.slot)
            .map_or(0, |s| s.tags);
        let held = (held_id, tags);
        let used = BTreeSet::from([A11yId::ROOT]);
        let (focus_w, focus_node, nodes) = (tree.focus(), A11yId::ROOT, Vec::new());
        let mut cx = Cx {
            tree,
            layout,
            env,
            strings,
            view,
            kids,
            scope,
            focus_w,
            tab_focus,
            held,
            used,
            nodes,
            focus_node,
            keep_f,
        };
        let mut root_kids = Vec::new();
        if let Some(midx) = scope {
            if let Some(mid) = cx.visit(midx, A11yId::ROOT, 0) {
                root_kids.push(mid);
                if cx.focus_node == A11yId::ROOT && fw.is_empty() {
                    cx.focus_node = mid;
                }
            }
        } else {
            for (i, w) in ws.iter().enumerate() {
                if w.parent.is_none() {
                    root_kids.extend(cx.visit(i, A11yId::ROOT, i as u32));
                }
            }
        }
        let mut live_ids = Vec::with_capacity(live.len());
        for e in live.iter().filter(|e| cx.used.insert(e.id)) {
            let role = match e.politeness {
                Politeness::Assertive => A11yRole::Alert,
                Politeness::Polite => A11yRole::Status,
            };
            let mut n = plain(e.id, role, e.text.clone());
            n.live = Some(e.politeness);
            cx.nodes.push(n);
            live_ids.push(e.id);
        }
        let host = scope.and_then(|_| root_kids.first().copied());
        match host.and_then(|m| cx.nodes.iter_mut().find(|n| n.id == m)) {
            Some(h) => h.children.extend(live_ids),
            None => root_kids.extend(live_ids),
        }
        let map: BTreeMap<_, _> = cx
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.id, i))
            .collect();
        let focus_order = fw
            .into_iter()
            .filter_map(|wid| map.get(&A11yId::widget(wid)).map(|&i| &cx.nodes[i]))
            .flat_map(
                |n| match n.role == A11yRole::TabList && !n.children.is_empty() {
                    true => n.children.clone(),
                    false => vec![n.id],
                },
            )
            .collect();
        let [sw, sh] = env.screen.size.map(i32::from);
        let mut root = plain(A11yId::ROOT, A11yRole::Window, String::new());
        root.bounds = Some(UiRect::px(0, 0, sw, sh));
        root.actions = held_id.map_or_else(Vec::new, |_| vec![A11yAction::Dismiss]);
        root.children = root_kids;
        let focus = if map.contains_key(&cx.focus_node) {
            cx.focus_node
        } else {
            A11yId::ROOT
        };
        let mut nodes = Vec::with_capacity(cx.nodes.len() + 1);
        nodes.push(root);
        nodes.extend(cx.nodes);
        A11yTree {
            root: A11yId::ROOT,
            focus,
            locale: env.locale.to_string(),
            direction: env.locale.direction(),
            nodes,
            focus_order,
        }
    }
}
