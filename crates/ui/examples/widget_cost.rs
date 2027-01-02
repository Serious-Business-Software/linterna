//! Release CPU microbenchmark for presentation ticks, excluding tree construction.
use game::{
    UiTree, WidgetId,
    widget::{Anchor, Place},
};
use std::{hint::black_box, time::Instant};
use ui::{UiEnv, UiView};

fn tree(count: u32, offset: u32) -> UiTree {
    let mut t = UiTree::default();
    t.screen(WidgetId(0), Place::screen(Anchor::Center), |n| {
        for id in (1..count).rev() {
            n.button(WidgetId(id + offset), "item");
        }
    });
    assert_eq!(t.widgets().len(), count as usize);
    t
}

fn main() {
    let env = UiEnv::headless();
    for count in [16, 256, 4096] {
        let trees = [tree(count, 0), tree(count, 1)];
        let iterations = 100_000 / count;
        for churn in [false, true] {
            let mut view = UiView::new();
            let mut times = Vec::new();
            for round in 0..13 {
                let start = Instant::now();
                for i in 0..iterations {
                    let index = usize::from(churn && i % 2 == 1);
                    view.advance(black_box(&trees[index]), 16, &env);
                    black_box(&view);
                }
                if round >= 2 {
                    times.push(start.elapsed().as_secs_f64() * 1e9 / f64::from(iterations));
                }
            }
            times.sort_by(f64::total_cmp);
            println!("{count},{churn},{:.2}", times[5]);
        }
    }
}

#[test]
fn exact_sorted_membership_drives_tweens() {
    let a = tree(4, 0);
    let b = tree(4, 1);
    assert_eq!(
        a.widget_ids().collect::<Vec<_>>(),
        (0..4).map(WidgetId).collect::<Vec<_>>()
    );
    let mut env = UiEnv::headless();
    let mut v = UiView::new();
    v.advance(&a, 0, &env);
    assert_eq!(v.appearing(WidgetId(0)), Some(0.));
    v.advance(&a, 1000, &env);
    assert_eq!(v.appearing(WidgetId(0)), None);
    v.advance(&b, 16, &env);
    assert_eq!(v.appearing(WidgetId(4)), Some(0.));
    env.reduce_motion = true;
    v.advance(&b, 1, &env);
    assert_eq!(v.appearing(WidgetId(4)), None);
}
