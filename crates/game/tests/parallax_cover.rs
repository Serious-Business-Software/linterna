//! A tiled layer can cover the view at any screen shape a game runs on (F-158): the renderer shows more world than
//! a 16:9 screen on a wide phone or a tall tablet, and the game's state does not know which.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::parallax::cover_half_extents;
use game::{Camera, Parallax, View};

/// The screens to cover, width by height: square, a tablet, a desktop, a wide phone and a very wide monitor.
const SCREENS: [[u32; 2]; 5] = [
    [1000, 1000],
    [2048, 1536],
    [1280, 720],
    [2622, 1206],
    [5120, 1440],
];

/// The renderer's visible half extents for `view` on `screen`, as `render::draw_list::camera_for_view` computes them.
fn visible(view: &View, screen: [u32; 2]) -> [f64; 2] {
    let aspect = f64::from(screen[0]) / f64::from(screen[1]);
    let half_h = f64::from(view.half_height.raw()) / 65536.0;
    let half_w = (half_h * aspect).max(half_h * 16.0 / 9.0);
    [half_w, half_w / aspect]
}

fn units(v: Fx) -> f64 {
    f64::from(v.raw()) / 65536.0
}

fn x_of(p: WorldPos) -> f64 {
    let d = WorldPos::from_units(Fx::ZERO, Fx::ZERO).delta_to(p);
    units(d.x)
}

#[test]
fn the_cover_extents_hold_every_screen_shape() {
    let view = View {
        center: WorldPos::from_units(Fx::from_int(3), Fx::from_int(-2)),
        half_height: Fx::from_int(15) / Fx::from_int(2),
    };
    let cover = cover_half_extents(&view);
    for screen in SCREENS {
        let [w, h] = visible(&view, screen);
        assert!(units(cover.x) >= w && units(cover.y) >= h, "{screen:?}");
    }
}

#[test]
fn a_covering_layer_leaves_no_gap_at_the_sides_while_the_camera_moves() {
    let size = Vec2Fx::new(Fx::from_int(32), Fx::from_int(16));
    for factor in [
        Fx::ZERO,
        Fx::ONE / Fx::from_int(6),
        Fx::from_int(2) / Fx::from_int(5),
        Fx::ONE,
    ] {
        let layer = Parallax::new(factor, Vec2Fx::new(Fx::from_int(40), Fx::from_int(7)))
            .tiled([true, false]);
        for step in 0..200 {
            // Steps of 0.37 units, so the copies' edges land everywhere relative to the view.
            let x = Fx::from_int(step) * Fx(24_248);
            let camera = Camera::new(
                WorldPos::from_units(x, Fx::from_int(7)),
                Fx::from_int(15) / Fx::from_int(2),
            );
            let view = camera.view();
            let cx = x_of(view.center);
            let copies = layer.covering(&camera, size);
            let left = copies
                .iter()
                .map(|p| x_of(*p) - 16.0)
                .fold(f64::MAX, f64::min);
            let right = copies
                .iter()
                .map(|p| x_of(*p) + 16.0)
                .fold(f64::MIN, f64::max);
            for screen in SCREENS {
                let [w, _] = visible(&view, screen);
                assert!(
                    left <= cx - w && right >= cx + w,
                    "factor {factor:?} step {step} screen {screen:?}"
                );
            }
            let mut xs: Vec<f64> = copies.iter().map(|p| x_of(*p)).collect();
            xs.sort_by(f64::total_cmp);
            assert!(
                xs.windows(2).all(|p| (p[1] - p[0] - 32.0).abs() < 1e-3),
                "copies touch edge to edge"
            );
        }
    }
}

#[test]
fn covering_matches_positions_on_an_untiled_axis() {
    let camera = Camera::new(
        WorldPos::from_units(Fx::from_int(5), Fx::from_int(1)),
        Fx::from_int(9),
    );
    let layer = Parallax::new(Fx::ONE / Fx::from_int(2), Vec2Fx::ZERO);
    let size = Vec2Fx::new(Fx::from_int(8), Fx::from_int(8));
    assert_eq!(
        layer.covering(&camera, size),
        layer.positions(&camera, size)
    );
}
