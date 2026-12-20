//! Headless report-only benchmark comparing one `Tactics` frame (step + layout + draw) with
//! screen-reader support inactive (`active == false`, skipping `A11yTree::build`) versus active
//! (`active == true`, building `A11yTree` and observing announcements).

use linterna::prelude::*;
use linterna::ui::a11y::{A11yTree, AnnouncementSpec, Announcer};
use linterna::ui::{Strings, Theme, UiEnv, UiView, draw, layout};
use samples::tactics::{ITEMS, Tactics, TacticsConfig, catalog, pick};
use std::time::{Duration, Instant};

const RUNS: usize = 30;

fn median_and_worst(mut times: Vec<Duration>) -> (Duration, Duration) {
    times.sort();
    (times[times.len() / 2], times[times.len() - 1])
}

#[test]
fn a11y_inactive_cost_benchmark() {
    let config = TacticsConfig { bag_slots: 488 };
    let mut s = Session::<Tactics>::new(config, 1, 1_000).unwrap();
    for id in [pick(0), ITEMS] {
        s.step(&Inputs {
            ui: Some(UiAction::Activate(id)),
            ..Inputs::default()
        });
    }
    let state = s.state().clone();
    let cat = catalog();
    let env = UiEnv::headless();
    let theme = Theme::default();
    let strings = Strings::new(Some(&cat), &env.locale);
    let view = Tactics::view(&state);
    let fresh = UiView::new();
    let mut out = DrawList::default();
    let mut ann = Announcer::new(Tactics::announcements().iter().map(AnnouncementSpec::from));
    let origin = WorldPos::from_units(Fx::ZERO, Fx::ZERO);
    let hw = Fx::from_int(10);

    let mut run_once = |active: bool, ann: &mut Announcer| -> Duration {
        let start = Instant::now();
        let tree = UiTree::of::<Tactics>(&state);
        let (laid, _) = layout(&tree, &theme, &env, &strings, &fresh, Some(&view));
        out.clear();
        draw(&tree, &laid, &theme, &env, &strings, &fresh, &mut out);
        if active {
            ann.observe(
                s.events(),
                s.event_positions(),
                origin,
                hw,
                &strings,
                &[],
                true,
                false,
            );
            let a11y = A11yTree::build(&tree, &laid, &env, &strings, &fresh, None, ann.active());
            assert!(!a11y.nodes.is_empty());
        }
        start.elapsed()
    };

    // Warm up caches once before sampling.
    let _ = run_once(false, &mut ann);
    let _ = run_once(true, &mut ann);

    let inactive: Vec<Duration> = (0..RUNS).map(|_| run_once(false, &mut ann)).collect();
    let active: Vec<Duration> = (0..RUNS).map(|_| run_once(true, &mut ann)).collect();
    let (in_med, in_max) = median_and_worst(inactive);
    let (ac_med, ac_max) = median_and_worst(active);
    println!("a11y bench inactive median {in_med:>10.1?}  worst {in_max:>10.1?}");
    println!("a11y bench active   median {ac_med:>10.1?}  worst {ac_max:>10.1?}");
    assert!(out.items().len() >= 500);
}
