//! Only the coming and going of named widgets starts tweens. Random trees over many frames, against a plain model that
//! compares whole sets of ids on every frame.

use game::widget::{Anchor, Axis, Node, Place};
use game::{Inputs, UiTree, WidgetId};
use std::collections::{BTreeMap, BTreeSet};
use ui::{APPEAR, DISAPPEAR, Resolver, Strings, Theme, UiEnv, UiPointer, UiView, layout};

/// A root, and the buttons in it: outside and inside a named scroll area, which may be missing.
#[derive(Clone, Debug, PartialEq)]
struct Root {
    id: u32,
    buttons: Vec<u32>,
    area: Option<(u32, Vec<u32>)>,
}

fn id(n: u32) -> WidgetId {
    WidgetId::of("w", n)
}

fn buttons(node: &mut Node, ids: &[u32]) {
    for &n in ids {
        node.button(id(n), "b");
    }
}

fn tree(roots: &[Root]) -> UiTree {
    let mut tree = UiTree::default();
    for root in roots {
        tree.screen(id(root.id), Place::screen(Anchor::Center), |node| {
            // Widgets without a name never count.
            node.label("text");
            node.column(|column| buttons(column, &root.buttons));
            if let Some((area, inside)) = &root.area {
                node.scroll(id(*area), Axis::Vertical, |s| buttons(s, inside));
            }
        });
    }
    tree
}

/// Every named widget with the named widgets around it. An id that comes again is left out, with all that is in it.
fn named(roots: &[Root]) -> Vec<(u32, Vec<u32>)> {
    let mut told = BTreeSet::new();
    let mut out = Vec::new();
    for root in roots {
        if !told.insert(root.id) {
            continue;
        }
        out.push((root.id, vec![]));
        for &b in &root.buttons {
            if told.insert(b) {
                out.push((b, vec![root.id]));
            }
        }
        if let Some((area, inside)) = &root.area
            && told.insert(*area)
        {
            out.push((*area, vec![root.id]));
            for &b in inside {
                if told.insert(b) {
                    out.push((b, vec![root.id, *area]));
                }
            }
        }
    }
    out
}

#[derive(Default)]
struct Model {
    clock: u64,
    seen: BTreeSet<u32>,
    appear: BTreeMap<u32, u64>,
    leaving: Vec<(u32, u64)>,
    /// The roots the resolver saw last.
    last: Vec<u32>,
}

impl Model {
    fn advance(&mut self, roots: &[Root], ms: u32, calm: bool) {
        self.clock += u64::from(ms);
        let named = named(roots);
        let now: BTreeSet<u32> = named.iter().map(|(id, _)| *id).collect();
        if calm {
            self.appear.clear();
            self.leaving.clear();
            self.last.clear();
            self.seen = now;
            return;
        }
        for (id, around) in &named {
            if !self.seen.contains(id) && around.iter().all(|a| self.seen.contains(a)) {
                self.appear.insert(*id, self.clock);
            }
        }
        for root in &self.last {
            if self.seen.contains(root) && !now.contains(root) {
                self.leaving.push((*root, self.clock));
            }
        }
        let clock = self.clock;
        self.appear
            .retain(|_, start| clock - *start < u64::from(APPEAR.duration_ms));
        self.leaving
            .retain(|(_, start)| clock - start < u64::from(DISAPPEAR.duration_ms));
        self.seen = now;
    }

    fn check(&self, view: &UiView, at: &str) {
        for n in 0..40 {
            let want = self.appear.get(&n).map(|s| APPEAR.at(self.clock - s));
            assert_eq!(view.appearing(id(n)), want, "{at}, widget {n}");
        }
        let leaving: Vec<(WidgetId, f32)> = self
            .leaving
            .iter()
            .map(|(n, s)| (id(*n), DISAPPEAR.at(self.clock - s)))
            .collect();
        assert_eq!(view.disappearing(), leaving, "{at}");
    }
}

/// The resolver sees the tree once in a frame, and the view keeps it to draw what leaves.
fn resolve(tree: &UiTree, env: &UiEnv, view: &mut UiView) {
    let strings = Strings::new(None, &env.locale);
    let (out, _) = layout(tree, &Theme::default(), env, &strings, view, None);
    let none = UiPointer::default();
    Resolver::new().resolve(
        tree,
        &out,
        env,
        view,
        none,
        &[],
        &[],
        &mut Inputs::default(),
    );
}

fn env(calm: bool) -> UiEnv {
    UiEnv {
        reduce_motion: calm,
        ..UiEnv::headless()
    }
}

fn pick(seed: u32, step: u32, n: u32, below: u32) -> u32 {
    fixed::rand_below(fixed::rand(seed, step, n, 12), below)
}

fn some_ids(seed: u32, step: u32, n: u32) -> Vec<u32> {
    (0..pick(seed, step, n, 4))
        .map(|k| 10 + pick(seed, step, n + 1 + k, 12))
        .collect()
}

#[test]
fn random_trees_tween_as_the_plain_model_says() {
    let (mut same, mut swapped, mut appeared, mut left) = (0, 0, 0, 0);
    for seed in 0..40 {
        let (mut view, mut model) = (UiView::new(), Model::default());
        let mut roots: Vec<Root> = Vec::new();
        for step in 0..120 {
            let before = named(&roots);
            match pick(seed, step, 0, 6) {
                0 => {
                    // Ids may come twice, in one root or in two.
                    roots = (0..pick(seed, step, 1, 4))
                        .map(|r| Root {
                            id: pick(seed, step, 10 * r + 2, 5),
                            buttons: some_ids(seed, step, 100 + 10 * r),
                            area: (pick(seed, step, 10 * r + 3, 2) == 0)
                                .then(|| (30 + r, some_ids(seed, step, 200 + 10 * r))),
                        })
                        .collect();
                }
                1 => {
                    // One for another, so the number of widgets stays.
                    if let Some(b) = roots.iter_mut().find_map(|r| r.buttons.first_mut()) {
                        *b = 10 + pick(seed, step, 4, 20);
                    }
                }
                // The same widgets in another order.
                2 => roots.reverse(),
                _ => {}
            }
            let calm = pick(seed, step, 5, 25) == 0;
            let ms = [0, 7, 16, 60, 400][pick(seed, step, 6, 5) as usize];
            let tree = tree(&roots);
            view.advance(&tree, ms, &env(calm));
            model.advance(&roots, ms, calm);
            model.check(&view, &format!("run {seed}, step {step}"));

            let now = named(&roots);
            let ids = |n: &[(u32, Vec<u32>)]| n.iter().map(|w| w.0).collect::<BTreeSet<_>>();
            same += u32::from(ids(&before) == ids(&now));
            swapped += u32::from(ids(&before) != ids(&now) && before.len() == now.len());
            appeared += model.appear.len();
            left += model.leaving.len();

            // A frame without a tick shows the resolver nothing.
            if pick(seed, step, 7, 4) != 0 {
                resolve(&tree, &env(calm), &mut view);
                if !calm {
                    let mut told = BTreeSet::new();
                    model.last = roots
                        .iter()
                        .map(|r| r.id)
                        .filter(|id| now.iter().any(|(n, a)| n == id && a.is_empty()))
                        .filter(|id| told.insert(*id))
                        .collect();
                }
            }
        }
    }
    assert!(same > 1000 && swapped > 50, "{same} {swapped}");
    assert!(appeared > 500 && left > 200, "{appeared} {left}");
}

#[test]
fn one_widget_for_another_starts_a_tween_at_the_same_count() {
    let with = |n| {
        tree(&[Root {
            id: 0,
            buttons: vec![n, 12],
            area: None,
        }])
    };
    let mut view = UiView::new();
    view.advance(&with(11), 0, &env(false));
    view.advance(&with(11), 1000, &env(false));
    assert_eq!(view.appearing(id(0)), None);
    for (n, ms) in [(13, 5), (10, 1000), (11, 1000)] {
        view.advance(&with(n), ms, &env(false));
        assert_eq!(view.appearing(id(n)), Some(0.0));
        assert_eq!(view.appearing(id(12)), None);
    }
}
