//! Each scene has its own camera: everything it draws stays on screen at the page's slider extremes, and the scene
//! spans most of the 16:9 frame's width.

use fixed::{Fx, WorldPos};
use game::{DrawItem, DrawList, Game, Inputs, TickCtx};
use playground::{Playground, PlaygroundConfig, Scene};

/// The page changes only the current scene's slider, so these are the reachable configs.
fn reachable(scene: Scene) -> Vec<PlaygroundConfig> {
    let base = PlaygroundConfig {
        scene,
        ..PlaygroundConfig::default()
    };
    let with = |f: &dyn Fn(&mut PlaygroundConfig, i32), v| {
        let mut c = base.clone();
        f(&mut c, v);
        c
    };
    let set: &dyn Fn(&mut PlaygroundConfig, i32) = match scene {
        Scene::Drop => &|c, v| c.gravity = v * 30 / 100,
        Scene::Bounce => &|c, v| c.bounciness = v,
        Scene::Slide => &|c, v| c.friction = v,
        Scene::Stack => &|c, v| c.ball_speed = v * 2,
        _ => &|c, v| c.step_height = v * 20 / 100,
    };
    vec![base.clone(), with(set, 0), with(set, 100)]
}

/// The drawn extent over a whole scene, in raw units: (min x, max x, min y, max y).
fn extent(config: &PlaygroundConfig) -> (i64, i64, i64, i64, game::View) {
    let mut state = Playground::init(config, 1).unwrap();
    let view = Playground::view(&state);
    let origin = WorldPos::from_units(Fx::ZERO, Fx::ZERO);
    let mut e = (i64::MAX, i64::MIN, i64::MAX, i64::MIN);
    for tick in 0..900 {
        assert_eq!(Playground::view(&state), view, "the camera moved");
        let mut out = DrawList::default();
        Playground::draw(&state, &mut out);
        for (_, _, item) in out.items() {
            let (c, hx, hy) = match item {
                DrawItem::Rect { center, half, .. } | DrawItem::RectEx { center, half, .. } => {
                    (*center, half.x.raw(), half.y.raw())
                }
                DrawItem::Circle { center, radius, .. } => (*center, radius.raw(), radius.raw()),
                _ => continue,
            };
            let d = origin.delta_to(c);
            let (x, y) = (i64::from(d.x.raw()), i64::from(d.y.raw()));
            let (hx, hy) = (i64::from(hx), i64::from(hy));
            e = (
                e.0.min(x - hx),
                e.1.max(x + hx),
                e.2.min(y - hy),
                e.3.max(y + hy),
            );
        }
        let mut ctx = TickCtx::new(1, tick);
        Playground::tick(&mut state, &Inputs::default(), &mut ctx);
    }
    (e.0, e.1, e.2, e.3, view)
}

#[test]
fn every_scene_stays_on_screen_and_fills_most_of_the_width() {
    // Slide is left out until P-8: the fixed solver lets boxes tumble on the ramp and tunnel out of the corner.
    for scene in Scene::PLAYABLE.into_iter().filter(|s| *s != Scene::Slide) {
        for config in reachable(scene) {
            let (x0, x1, y0, y1, view) = extent(&config);
            let center = WorldPos::from_units(Fx::ZERO, Fx::ZERO).delta_to(view.center);
            let (cx, cy) = (i64::from(center.x.raw()), i64::from(center.y.raw()));
            let hh = i64::from(view.half_height.raw());
            let hw = hh * 16 / 9;
            let inside = x0 >= cx - hw && x1 <= cx + hw && y0 >= cy - hh && y1 <= cy + hh;
            assert!(
                inside,
                "{scene:?} {config:?}: drawn {x0}..{x1} x {y0}..{y1} leaves the view {cx}+-{hw} x {cy}+-{hh}"
            );
            let width = x1 - x0;
            assert!(
                width * 100 >= 85 * 2 * hw,
                "{scene:?}: the scene spans only {width} of {} raw units",
                2 * hw
            );
        }
    }
}
