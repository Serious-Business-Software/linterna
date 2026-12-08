//! The runner works out the safe part of the world view (M-30) from the camera it draws with and the screen's
//! covered edges, so a portrait game can keep its HUD clear of the camera housing and the home indicator.

use fixed::{Fx, WorldPos};
use game::View;
use game::platform::SafeView;
use render::draw_list::camera_for_view_in;
use render::present::Camera;
use runtime::platform::{safe_fractions, safe_view};

fn units(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

#[test]
fn with_no_covered_edges_the_safe_view_is_the_whole_view() {
    let camera = Camera {
        center: units(0, 0),
        half_extent_units: [585.0, 1271.9],
    };
    assert_eq!(
        safe_view(&camera, units(0, 0), [0.0; 4]),
        SafeView {
            left: 585,
            top: 1271,
            right: 585,
            bottom: 1271,
        }
    );
}

#[test]
fn distances_are_from_the_view_centre_not_the_camera_centre() {
    let camera = Camera {
        center: units(110, -40),
        half_extent_units: [600.0, 1000.0],
    };
    assert_eq!(
        safe_view(&camera, units(100, 0), [0.0; 4]),
        SafeView {
            left: 590,
            top: 960,
            right: 610,
            bottom: 1040,
        }
    );
}

#[test]
fn a_portrait_phone_keeps_the_hud_inside_its_insets() {
    // An iPhone 17 Pro held upright: 1206 by 2622 pixels, 186 covered at the top and 102 at the bottom.
    let (size, insets) = ([1206, 2622], [186, 102, 0, 0]);
    let safe = safe_fractions(size, insets);
    let view = View {
        center: units(0, 0),
        half_height: Fx::ratio(1170 * 9, 32),
    };
    let camera = camera_for_view_in(&view, 1206.0 / 2622.0, safe);
    let got = safe_view(&camera, view.center, safe);
    // The view is fitted and centred inside the safe part, so it reaches equally far up and down.
    assert_eq!(got.left, 585);
    assert_eq!(got.right, 585);
    assert!((got.top - got.bottom).abs() <= 1, "{got:?}");
    // The visible world is 1170 units across 1206 pixels, so the safe height is the uncovered pixels scaled.
    let expected = (2622.0 - 186.0 - 102.0) * 1170.0 / 1206.0 / 2.0;
    assert!((f64::from(got.top) - expected).abs() <= 2.0, "{got:?}");
    assert!(got.top < 1266, "inside a 2532 unit frame: {got:?}");
}

#[test]
fn edges_are_rounded_inwards_and_bad_fractions_ignored() {
    let camera = Camera {
        center: units(0, 0),
        half_extent_units: [100.5, 100.5],
    };
    let got = safe_view(&camera, units(0, 0), [0.1, f32::NAN, 0.9, -0.2]);
    assert_eq!(
        got,
        SafeView {
            left: 80,
            top: 100,
            right: 100,
            bottom: 100,
        }
    );
}
