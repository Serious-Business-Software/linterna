//! How many lamps cast at each level of detail, and which lights of a scene are left to choose them from.

use game::d3::{Camera3d, DrawList3d, Projection3d};
use game::render::Detail;
use render::d3::detail::lamp_cost;
use render::d3::light_cells::{CellLight, MAX_LIGHTS, light_cells};
use render_core::frame3d::build_frames_3d;

#[test]
fn less_detail_has_fewer_lamps_or_smaller_maps() {
    let costs = Detail::ALL.map(|detail| lamp_cost(detail, false));
    for pair in costs.windows(2) {
        assert!(pair[1].lamps <= pair[0].lamps && pair[1].side <= pair[0].side);
    }
    for cost in costs {
        // Eight are what the shaders have room for, and the maps of two stand side by side.
        assert!((2..=8).contains(&cost.lamps) && cost.lamps % 2 == 0);
        assert!(cost.side.is_power_of_two());
    }
    // A weak device has the middle level at most.
    let weak = Detail::ALL.map(|detail| lamp_cost(detail, true));
    assert_eq!(weak, [costs[2], costs[2], costs[2], costs[3]]);
}

#[test]
fn the_lists_tell_which_lights_they_have() {
    let mut list = DrawList3d::new();
    list.set_camera(Camera3d::look_at(
        fixed::WorldPos3::ORIGIN,
        fixed::WorldPos3::from_units(fixed::Fx::ZERO, fixed::Fx::ZERO, fixed::Fx::from_int(-1)),
        fixed::Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: fixed::Angle::from_degrees(60),
            near: fixed::Fx::ratio(1, 10),
            far: fixed::Fx::from_int(50),
        },
    ));
    let frame = &build_frames_3d(&list, &list, 1.0, [64, 64])[0];
    let light = |ahead: f32| {
        let white = [1.0, 1.0, 1.0, 1.0];
        CellLight([[0.0, 0.0, -ahead, 1.0], white, [0.0; 4], [0.0; 4]])
    };
    let few = [light(5.0), light(-20.0), light(9.0)];
    assert_eq!(light_cells(frame, &few).kept, [0, 1, 2]);
    // With too many, those out of view go first.
    let many: Vec<CellLight> = (0..MAX_LIGHTS + 9)
        .map(|k| light(if k % 20 == 3 { -20.0 } else { 5.0 }))
        .collect();
    let cells = light_cells(frame, &many);
    let in_view = (0..many.len()).filter(|k| k % 20 != 3);
    assert_eq!(cells.kept, in_view.take(MAX_LIGHTS).collect::<Vec<_>>());
    assert_eq!(cells.left_out, 2);
}
