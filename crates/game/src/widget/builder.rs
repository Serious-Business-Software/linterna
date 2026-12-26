//! The builder a game declares widgets with: containers take a closure for their children, and every method returns
//! a [`Decl`] whose modifiers chain.

use super::{
    Anchor, Axis, Justify, Place, Role, Size, SliderRange, SlotContent, Span, TextRef, UiTree,
    Widget,
};
use crate::a11y::A11yRole;
use crate::prelude::*;
use crate::{SpriteId, UiDir, WidgetId};
use fixed::Fx;

/// Returned by every builder method; modifiers chain on it. A widget left out of the tree (Fixed rule 4) gives a
/// `Decl` whose modifiers do nothing.
pub struct Decl<'a> {
    widget: Option<&'a mut Widget>,
}

impl Decl<'_> {
    fn set(&mut self, f: impl FnOnce(&mut Widget)) -> &mut Self {
        if let Some(w) = self.widget.as_deref_mut() {
            f(w);
        }
        self
    }
    pub fn enabled(&mut self, on: bool) -> &mut Self {
        self.set(|w| w.enabled = on)
    }
    pub fn tooltip(&mut self, t: TextRef) -> &mut Self {
        self.set(|w| w.tooltip = Some(t))
    }
    pub fn nav(&mut self, dir: UiDir, to: WidgetId) -> &mut Self {
        self.set(|w| w.nav[dir as usize] = Some(to))
    }
    pub fn wrap(&mut self) -> &mut Self {
        self.set(|w| w.wrap = true)
    }
    pub fn class(&mut self, c: &'static str) -> &mut Self {
        self.set(|w| w.class = Some(c))
    }
    pub fn width(&mut self, s: Size) -> &mut Self {
        self.set(|w| w.width = s)
    }
    pub fn height(&mut self, s: Size) -> &mut Self {
        self.set(|w| w.height = s)
    }
    pub fn min(&mut self, width: u16, height: u16) -> &mut Self {
        self.set(|w| w.min = [width, height])
    }
    pub fn max(&mut self, width: u16, height: u16) -> &mut Self {
        self.set(|w| w.max = [width, height])
    }
    pub fn padding(&mut self, p: [u16; 4]) -> &mut Self {
        self.set(|w| w.padding = p)
    }
    pub fn gap(&mut self, g: u16) -> &mut Self {
        self.set(|w| w.gap = g)
    }
    pub fn justify(&mut self, j: Justify) -> &mut Self {
        self.set(|w| w.justify = j)
    }
    pub fn align(&mut self, a: Anchor) -> &mut Self {
        self.set(|w| w.align = a)
    }
    pub fn max_lines(&mut self, n: u8) -> &mut Self {
        self.set(|w| w.max_lines = n)
    }
    pub fn alternate(&mut self) -> &mut Self {
        self.set(|w| w.alternate = true)
    }
    pub fn selected(&mut self, on: bool) -> &mut Self {
        self.set(|w| w.selected = on)
    }
    pub fn order(&mut self, n: u16) -> &mut Self {
        self.set(|w| w.order = Some(n))
    }
    pub fn a11y_name(&mut self, name: impl Into<TextRef>) -> &mut Self {
        self.set(|w| w.a11y_name = Some(name.into()))
    }
    pub fn a11y_value(&mut self, value: impl Into<TextRef>) -> &mut Self {
        self.set(|w| w.a11y_value = Some(value.into()))
    }
    pub fn a11y_description(&mut self, desc: impl Into<TextRef>) -> &mut Self {
        self.set(|w| w.a11y_description = Some(desc.into()))
    }
    pub fn a11y_role(&mut self, role: A11yRole) -> &mut Self {
        self.set(|w| w.a11y_role = Some(role))
    }
    pub fn expanded(&mut self, on: bool) -> &mut Self {
        self.set(|w| w.expanded = Some(on))
    }
    pub fn a11y_hidden(&mut self, hidden: bool) -> &mut Self {
        self.set(|w| w.a11y_hidden = hidden)
    }
    /// Optional placement override for a `Role::Element` inside a root panel (for example `Place::world(...)`).
    /// Ignored by `ui::layout` on every role other than `Role::Element`.
    pub fn place(&mut self, place: Place) -> &mut Self {
        self.set(|w| w.place = Some(place))
    }
}

/// Where children are declared: a root panel or a container.
pub struct Node<'a> {
    pub(super) tree: &'a mut UiTree,
    pub(super) parent: usize,
    pub(super) depth: usize,
}

fn named(role: Role, id: WidgetId, label: Option<TextRef>) -> Widget {
    let mut w = Widget::new(role);
    w.id = Some(id);
    w.label = label;
    w
}

impl Node<'_> {
    fn leaf(&mut self, w: Widget) -> Decl<'_> {
        let index = self.tree.push(Some(self.parent), self.depth, w);
        Decl {
            widget: index.map(|i| self.tree.widget_mut(i)),
        }
    }

    /// A container's children run only when it is in the tree; a left-out container leaves them all out.
    fn container(&mut self, w: Widget, f: impl FnOnce(&mut Node)) -> Decl<'_> {
        let index = self.tree.push(Some(self.parent), self.depth, w);
        if let Some(parent) = index {
            f(&mut Node {
                tree: &mut *self.tree,
                parent,
                depth: self.depth + 1,
            });
        }
        Decl {
            widget: index.map(|i| self.tree.widget_mut(i)),
        }
    }

    fn axis(role: Role, axis: Axis) -> Widget {
        let mut w = Widget::new(role);
        w.axis = axis;
        w
    }

    pub fn row(&mut self, f: impl FnOnce(&mut Node)) -> Decl<'_> {
        self.container(Node::axis(Role::Row, Axis::Horizontal), f)
    }
    pub fn column(&mut self, f: impl FnOnce(&mut Node)) -> Decl<'_> {
        self.container(Node::axis(Role::Column, Axis::Vertical), f)
    }
    pub fn grid(&mut self, columns: u16, f: impl FnOnce(&mut Node)) -> Decl<'_> {
        let mut w = Widget::new(Role::Grid);
        w.columns = columns.max(1);
        self.container(w, f)
    }
    pub fn stack(&mut self, f: impl FnOnce(&mut Node)) -> Decl<'_> {
        self.container(Widget::new(Role::Stack), f)
    }
    pub fn scroll(&mut self, id: WidgetId, axis: Axis, f: impl FnOnce(&mut Node)) -> Decl<'_> {
        let mut w = named(Role::Scroll, id, None);
        w.axis = axis;
        self.container(w, f)
    }
    /// A vertical scroll whose children are rows.
    pub fn list(&mut self, id: WidgetId, f: impl FnOnce(&mut Node)) -> Decl<'_> {
        let mut w = named(Role::List, id, None);
        w.axis = Axis::Vertical;
        self.container(w, f)
    }
    pub fn label(&mut self, text: impl Into<TextRef>) -> Decl<'_> {
        let mut w = Widget::new(Role::Label);
        w.label = Some(text.into());
        self.leaf(w)
    }
    pub fn rich(&mut self, spans: Vec<Span>) -> Decl<'_> {
        let mut w = Widget::new(Role::Rich);
        w.spans = spans;
        self.leaf(w)
    }
    pub fn image(&mut self, sprite: SpriteId, frame: u16) -> Decl<'_> {
        let mut w = Widget::new(Role::Image);
        w.image = Some((sprite, frame));
        self.leaf(w)
    }
    pub fn spacer(&mut self) -> Decl<'_> {
        self.leaf(Widget::new(Role::Spacer))
    }
    pub fn button(&mut self, id: WidgetId, label: impl Into<TextRef>) -> Decl<'_> {
        self.leaf(named(Role::Button, id, Some(label.into())))
    }
    pub fn toggle(&mut self, id: WidgetId, label: impl Into<TextRef>, on: bool) -> Decl<'_> {
        let mut w = named(Role::Toggle, id, Some(label.into()));
        w.value = i32::from(on);
        self.leaf(w)
    }
    pub fn slider(
        &mut self,
        id: WidgetId,
        label: impl Into<TextRef>,
        value: Fx,
        range: SliderRange,
    ) -> Decl<'_> {
        let mut w = named(Role::Slider, id, Some(label.into()));
        w.value = value.raw();
        w.range = Some(range);
        self.leaf(w)
    }
    /// A bar from 0 to 1; `value` is clamped to that range.
    pub fn progress(&mut self, value: Fx) -> Decl<'_> {
        let mut w = Widget::new(Role::Progress);
        w.value = value.raw().clamp(0, Fx::ONE.raw());
        self.leaf(w)
    }
    /// One tab per label, kept as text spans; `open` is the open tab's index.
    pub fn tabs(&mut self, id: WidgetId, labels: &[TextRef], open: u16) -> Decl<'_> {
        let mut w = named(Role::Tabs, id, None);
        w.spans = labels
            .iter()
            .map(|l| Span::Text {
                text: l.clone(),
                color: None,
            })
            .collect();
        w.tabs = labels.len().min(usize::from(u16::MAX)) as u16;
        w.value = i32::from(open);
        self.leaf(w)
    }
    pub fn slot(&mut self, id: WidgetId, content: Option<SlotContent>, accepts: u32) -> Decl<'_> {
        let mut w = named(Role::Slot, id, None);
        w.slot = content;
        w.accepts = accepts;
        self.leaf(w)
    }
    /// A single-line field of at most `max_bytes` (1..=128) bytes.
    pub fn text_field(&mut self, id: WidgetId, value: &str, max_bytes: u8) -> Decl<'_> {
        let mut w = named(Role::TextField, id, None);
        w.text = Some(value.to_string());
        w.max_bytes = max_bytes;
        self.leaf(w)
    }
    /// Declares a focusable non-UI element (drawn by the game, not by `ui::draw`).
    /// Accepts `Focus`, `Activate`, and (with `.alternate()`) `Alternate`.
    pub fn element(&mut self, id: WidgetId, label: impl Into<TextRef>) -> Decl<'_> {
        self.leaf(named(Role::Element, id, Some(label.into())))
    }
}
