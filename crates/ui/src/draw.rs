//! Drawing (Fixed rules 16 and 17): the UI appends ordinary draw items to the game's list, in `Space::Screen`,
//! layers 100 to 127, with ids from [`UI_IDS`] upward in tree order and `snap` set. An empty tree appends nothing.

mod overlay;
mod paint;
mod values;
mod widgets;

pub use paint::text_color;

use crate::{Layout, SLIDE, Strings, Theme, UiEnv, UiView, WidgetState};
use game::widget::{Role, UiTree};
use game::{DrawIds, DrawList, Rgba, WidgetId};
use paint::{Painter, Px, clip_of};

/// The first draw id the UI uses; each item takes the next, in tree order.
pub const UI_IDS: u32 = 0xF000_0000;
/// The layer of the first screen; later screens take the next layers, up to 109.
pub const SCREEN_LAYER: i8 = 100;
/// The layer of a modal's scrim, under every modal.
pub const SCRIM_LAYER: i8 = 110;
/// The layer of the first modal; later modals take the next layers, up to 119.
pub const MODAL_LAYER: i8 = 111;
/// The layer of the tooltip.
pub const TOOLTIP_LAYER: i8 = 126;
/// The layer of the drag ghost.
pub const GHOST_LAYER: i8 = 127;

/// Everything drawing one tree reads.
pub(crate) struct Scene<'a> {
    pub tree: &'a UiTree,
    pub layout: &'a Layout,
    pub env: &'a UiEnv,
    pub view: &'a UiView,
    pub strings: &'a Strings<'a>,
    /// The tree's repaired focus, found once per draw rather than once per widget.
    pub focus: Option<WidgetId>,
}

impl Scene<'_> {
    /// Whether the widget at `i` and every container around it are enabled.
    fn enabled(&self, i: usize) -> bool {
        let widgets = self.tree.widgets();
        let chain = std::iter::successors(Some(i), |&k| widgets[k].parent);
        chain.into_iter().all(|k| widgets[k].enabled)
    }

    /// Whether the widget at `i` is marked selected or is the held slot.
    fn selected(&self, i: usize) -> bool {
        let w = &self.tree.widgets()[i];
        w.selected || (w.id.is_some() && self.tree.held() == w.id)
    }

    /// The state the widget at `i` is drawn in: disabled, then pressed, focused, selected (or the held slot) and
    /// hovered, else normal.
    pub fn state(&self, i: usize) -> WidgetState {
        let w = &self.tree.widgets()[i];
        let is = |id: Option<WidgetId>| w.id.is_some() && id == w.id;
        if !self.enabled(i) {
            WidgetState::Disabled
        } else if is(self.view.pressed()) {
            WidgetState::Pressed
        } else if is(self.focus) {
            WidgetState::Focused
        } else if self.selected(i) {
            WidgetState::Selected
        } else if is(self.view.hover()) {
            WidgetState::Hovered
        } else {
            WidgetState::Normal
        }
    }

    /// The widget at `i`'s rectangle in whole virtual pixels.
    pub fn rect(&self, i: usize) -> Px {
        self.layout.rect_at(i).to_px()
    }
}

/// Appends `tree` as laid out in `layout`, in `theme` for `env`, to `out` (Fixed rule 17), with the roots leaving
/// the tree fading out after it (Fixed rule 18). Draws nothing for an empty tree with nothing leaving.
pub fn draw(
    tree: &UiTree,
    layout: &Layout,
    theme: &Theme,
    env: &UiEnv,
    strings: &Strings,
    view: &UiView,
    out: &mut DrawList,
) {
    if tree.is_empty() && view.leaving.is_empty() {
        return;
    }
    let scene = Scene {
        tree,
        layout,
        env,
        view,
        strings,
        focus: tree.focus(),
    };
    let mut p = Painter {
        out,
        ids: DrawIds::new(UI_IDS),
        layer: SCREEN_LAYER,
        clip: None,
        theme,
        shift: 0,
        alpha: 1.0,
    };
    let appear = |id: Option<WidgetId>| {
        let t = id.and_then(|id| view.appearing(id))?;
        Some(((1.0 - t) * SLIDE, t))
    };
    paint(&mut p, &scene, None, appear);
    for l in &view.leaving {
        let (tree, layout) = (&l.snap.0, &l.snap.1);
        let old = Scene {
            tree,
            layout,
            focus: tree.focus(),
            ..scene
        };
        let root = tree.widgets()[l.root].id;
        let motion = view.leaving_motion(l);
        paint(&mut p, &old, Some(l.root), |id| {
            (id == root).then_some(motion)
        });
    }
    (p.shift, p.alpha) = (0, 1.0);
    overlay::tooltip(&mut p, &scene);
    overlay::ghost(&mut p, &scene);
}

/// Draws the scene's widgets (only those under root `only` when given), each moved down and faded by its own
/// `motion` and its containers', then the scroll bars and the focus ring.
fn paint(
    p: &mut Painter,
    scene: &Scene,
    only: Option<usize>,
    motion: impl Fn(Option<WidgetId>) -> Option<(f32, f32)>,
) {
    let (tree, layout, env, theme) = (scene.tree, scene.layout, scene.env, p.theme);
    // Items inside a scroll area are cut to its viewport (Fixed rule 17).
    let clip = |i: usize| layout.clip(i).map(|r| clip_of(r.to_px()));
    let widgets = tree.widgets();
    let mut layers = vec![SCREEN_LAYER; widgets.len()];
    let mut roots = vec![0; widgets.len()];
    let mut moves = vec![(0.0, 1.0); widgets.len()];
    let (mut screens, mut modals) = (0, 0);
    for (i, w) in widgets.iter().enumerate() {
        let (dy, alpha) = w.parent.map_or((0.0, 1.0), |q| moves[q]);
        let (own_dy, own_alpha) = motion(w.id).unwrap_or((0.0, 1.0));
        moves[i] = (dy + own_dy, alpha * own_alpha);
        roots[i] = w.parent.map_or(i, |q| roots[q]);
        let shown = only.is_none_or(|r| r == roots[i]);
        (p.shift, p.alpha) = (moves[i].0.round() as i32, moves[i].1);
        layers[i] = match (w.parent, w.role) {
            (Some(parent), _) => layers[parent],
            (None, Role::Modal) => {
                (p.layer, p.clip) = (SCRIM_LAYER, None);
                let scrim = theme.color("scrim", env.contrast);
                if shown {
                    p.shift = 0;
                    let [w, h] = env.screen.size.map(i32::from);
                    p.fill([0, 0, w, h], scrim.unwrap_or(Rgba::new(0, 0, 0, 179)));
                }
                modals += 1;
                MODAL_LAYER + (modals - 1).min(MODAL_LAYER_COUNT)
            }
            (None, _) => {
                screens += 1;
                SCREEN_LAYER + (screens - 1).min(SCREEN_LAYER_COUNT)
            }
        };
        if shown && w.role != Role::Element {
            (p.layer, p.clip, p.shift) = (layers[i], clip(i), moves[i].0.round() as i32);
            widget(p, scene, i);
        }
    }
    let moved = |p: &mut Painter, i: usize| {
        (p.layer, p.clip) = (layers[i], clip(i));
        (p.shift, p.alpha) = (moves[i].0.round() as i32, moves[i].1);
        only.is_none_or(|r| r == roots[i])
    };
    // Scroll bars draw over their content, in their root's layer.
    for (i, w) in widgets.iter().enumerate() {
        if matches!(w.role, Role::Scroll | Role::List) && moved(p, i) {
            let text = theme
                .style(w.role, w.class, scene.state(i), env.contrast)
                .text;
            values::scroll_bar(p, scene, i, text);
        }
    }
    // The focus ring, 3 wide outside the focused widget, over its neighbours in its root's layer.
    if let Some(i) = tree.focus().and_then(|id| tree.index(id))
        && widgets[i].role != Role::Element
        && moved(p, i)
    {
        p.ring(scene.rect(i), 3, theme.focus_color(env.contrast));
    }
}

/// How many layers past the first screens and modals may take.
const SCREEN_LAYER_COUNT: i8 = 9;
const MODAL_LAYER_COUNT: i8 = 8;

/// Draws the widget at tree index `i`: its box in its style and state.
fn widget(p: &mut Painter, scene: &Scene, i: usize) {
    let w = &scene.tree.widgets()[i];
    let state = scene.state(i);
    if w.role == Role::Tabs {
        return values::tabs(p, scene, i, state);
    }
    let style = p.theme.style(w.role, w.class, state, scene.env.contrast);
    p.frame(scene.rect(i), &style);
    widgets::content(p, scene, i, &style);
    if scene.selected(i) {
        // Selection is a 4 wide bar inside the left edge, not only a colour.
        let [x, y, _, h] = scene.rect(i);
        p.fill([x, y, 4, h], p.theme.focus_color(scene.env.contrast));
    }
}
