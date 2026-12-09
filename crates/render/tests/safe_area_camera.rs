//! A phone's camera housing, rounded corners and home indicator cover parts of the screen (F-157). The world still
//! fills the whole screen, but the camera places the game's `View` inside the safe part, so what the game asked to
//! show stays clear of them.

use fixed::{Fx, WorldPos};
use game::View;
use render::draw_list::{camera_for_view, camera_for_view_in};
use render::present::Camera;

const ASPECT: f32 = 2622.0 / 1206.0;

fn view() -> View {
    View {
        center: WorldPos::from_units(Fx::from_int(100), Fx::from_int(50)),
        half_height: Fx::from_int(10),
    }
}

/// Where a world point lands on screen, as fractions from the left and from the top.
fn on_screen(camera: &Camera, x: f32, y: f32) -> [f32; 2] {
    let c = render::present::relative_units(camera.center, WorldPos::default());
    let [hw, hh] = camera.half_extent_units;
    [0.5 + (x - c[0]) / (2.0 * hw), 0.5 - (y - c[1]) / (2.0 * hh)]
}

#[test]
fn no_insets_give_the_plain_camera() {
    let plain = camera_for_view(&view(), ASPECT);
    let safe = camera_for_view_in(&view(), ASPECT, [0.0; 4]);
    assert_eq!(safe.center, plain.center);
    assert_eq!(safe.half_extent_units, plain.half_extent_units);
}

#[test]
fn the_view_fits_inside_the_safe_part_of_a_phone_screen() {
    // An iPhone in landscape: 62 of 874 points on each side, 21 of 402 at the bottom.
    let [l, t, r, b] = [62.0 / 874.0, 0.0, 62.0 / 874.0, 21.0 / 402.0];
    let camera = camera_for_view_in(&view(), ASPECT, [l, t, r, b]);
    assert!(
        (camera.half_extent_units[0] / camera.half_extent_units[1] - ASPECT).abs() < 1e-4,
        "pixels stay square"
    );
    let [cx, cy] = on_screen(&camera, 100.0, 50.0);
    assert!((cx - 0.5).abs() < 1e-4, "equal side insets keep it centred");
    assert!(
        (cy - (t + (1.0 - b)) / 2.0).abs() < 1e-3,
        "centred in the safe height: {cy}"
    );
    let top = on_screen(&camera, 100.0, 60.0)[1];
    let bottom = on_screen(&camera, 100.0, 40.0)[1];
    assert!(
        top >= t - 1e-4 && bottom <= 1.0 - b + 1e-4,
        "{top} {bottom}"
    );
    assert!(
        (bottom - (1.0 - b)).abs() < 1e-3,
        "the view's height fills the safe height"
    );
    let half_w = 10.0 * 16.0 / 9.0;
    let left = on_screen(&camera, 100.0 - half_w, 50.0)[0];
    let right = on_screen(&camera, 100.0 + half_w, 50.0)[0];
    assert!(
        left >= l - 1e-4 && right <= 1.0 - r + 1e-4,
        "{left} {right}"
    );
}

#[test]
fn an_inset_on_one_side_moves_the_view_away_from_it() {
    let camera = camera_for_view_in(&view(), ASPECT, [0.1, 0.0, 0.0, 0.0]);
    let [cx, _] = on_screen(&camera, 100.0, 50.0);
    assert!((cx - 0.55).abs() < 1e-3, "{cx}");
}

#[test]
fn nonsense_insets_are_ignored() {
    let plain = camera_for_view(&view(), ASPECT);
    let safe = camera_for_view_in(&view(), ASPECT, [f32::NAN, -1.0, f32::INFINITY, 0.0]);
    assert_eq!(safe.half_extent_units, plain.half_extent_units);
}
