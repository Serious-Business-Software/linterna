//! Conformance test 41 of the UI toolkit contract, report only: the headless cost of one frame of UI for the tactics
//! sample with its bag open at 500 widgets: building the tree, the simulation's check and apply of one action, layout,
//! resolving a tick of pointer input, and drawing. It prints the median and worst of each part; no limit is frozen yet.
//! Run it with `cargo test -p samples --release --test ui_frame_budget_benchmark -- --nocapture`.

use linterna::prelude::*;
use linterna::ui::{Resolver, Strings, Theme, UiEnv, UiPointer, UiView, draw, layout};
use samples::tactics::*;
use std::time::{Duration, Instant};

const RUNS: usize = 30;

fn report(name: &str, mut times: Vec<Duration>) {
    times.sort();
    let median = times[times.len() / 2];
    let worst = times[times.len() - 1];
    println!("ui bench {name:<8} median {median:>10.1?}  worst {worst:>10.1?}");
}

fn timed(mut f: impl FnMut()) -> Vec<Duration> {
    (0..RUNS)
        .map(|_| {
            let start = Instant::now();
            f();
            start.elapsed()
        })
        .collect()
}

#[test]
fn ui_frame_budget_benchmark() {
    let config = TacticsConfig { bag_slots: 488 };
    let mut s = Session::<Tactics>::new(config, 1, 1_000).unwrap();
    for id in [pick(0), ITEMS] {
        s.step(&Inputs {
            ui: Some(UiAction::Activate(id)),
            ..Inputs::default()
        });
        assert_eq!(s.ui_rejection(), None);
    }
    let state = s.state().clone();
    let tree = UiTree::of::<Tactics>(&state);
    let widgets = tree.widgets().len();
    println!("ui bench widgets {widgets}");
    assert!(widgets >= 500, "{widgets} widgets");

    let (env, theme) = (UiEnv::headless(), Theme::default());
    let strings = Strings::new(None, &env.locale);
    let view = Tactics::view(&state);
    let fresh = UiView::new();

    report("tree", timed(|| drop(UiTree::of::<Tactics>(&state))));
    let mut n = 0;
    report(
        "check",
        timed(|| {
            n = (n + 1) % 400;
            s.step(&Inputs {
                ui: Some(UiAction::Focus(bag_slot(n))),
                ..Inputs::default()
            });
        }),
    );
    assert_eq!(s.ui_rejection(), None);
    report(
        "layout",
        timed(|| drop(layout(&tree, &theme, &env, &strings, &fresh, Some(&view)))),
    );
    let (laid, _) = layout(&tree, &theme, &env, &strings, &fresh, Some(&view));
    let [x, y, w, h] = laid.rect(bag_slot(3)).unwrap().to_px();
    let pointer = UiPointer {
        pos: Some(Vec2Fx::new(
            Fx::from_int(x + w / 2),
            Fx::from_int(y + h / 2),
        )),
        ..UiPointer::default()
    };
    let mut resolver = Resolver::with_tick_rate(Tactics::TICK_RATE);
    let mut live = UiView::new();
    report(
        "resolve",
        timed(|| {
            let mut inputs = Inputs::default();
            resolver.resolve(
                &tree,
                &laid,
                &env,
                &mut live,
                pointer,
                &[],
                &[],
                &mut inputs,
            );
        }),
    );
    let mut out = DrawList::default();
    report(
        "draw",
        timed(|| {
            out.clear();
            draw(&tree, &laid, &theme, &env, &strings, &fresh, &mut out);
        }),
    );
    println!("ui bench items {}", out.items().len());
    assert!(out.items().len() >= widgets);
}
