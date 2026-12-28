//! The shadow map leaves out what cannot darken anything in view, and that changes no byte of a picture.

mod support {
    pub mod cameras;
}

use fixed::{Fx, QuatFx, Vec3Fx};
use game::Color;
use game::d3::{DrawItem3d, DrawList3d, Material3d, Pose3d, Primitive3d};
use render::capture::Capturer;
use support::cameras::{at, both, camera, flat, narrow};

/// A row of posts along the light: those whose shadows fall beside the view are left out of the shadow map.
#[test]
fn a_shadow_beside_the_view_is_left_out() {
    let mut cap = Capturer::new().unwrap();
    let mut drawn = Vec::new();
    for (turn, soft) in (0..24).map(|i| (i, [0, 3, 8][i as usize % 3])) {
        let mut list = DrawList3d::new();
        let eye = [turn * 6 - 70, 25 + turn % 5 * 9, 50 - turn % 7 * 12];
        let to = [eye[0] / 2 + turn % 4 * 8, 0, eye[2] - 40];
        let projection = if turn % 4 == 3 { flat(12) } else { narrow(35) };
        list.set_camera(camera(eye, to, projection));
        list.set_shadow_radius_texels(soft);
        let slope = [Fx::ratio(turn % 9 - 4, 3), Fx::ratio(turn % 7 - 3, 3)];
        list.push(
            1,
            DrawItem3d::Light {
                kind: game::d3::Light3dKind::Directional {
                    direction: Vec3Fx::new(slope[0], Fx::from_int(-1), slope[1]),
                },
                color: Color::White,
                intensity: Fx::ONE,
                shadows: true,
            },
        );
        let mut solid = |pos, [w, h, d]: [i32; 3], shape| {
            let item = DrawItem3d::Primitive {
                pose: Pose3d {
                    pos,
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::new(Fx::ratio(w, 10), Fx::ratio(h, 10), Fx::ratio(d, 10)),
                shape,
                material: Material3d::pbr(Color::White),
                cast_shadows: true,
            };
            list.push(2, item);
        };
        solid(at(0, -3, 0), [400, 6, 400], Primitive3d::Box);
        for i in 0..100 {
            let pos = at(i % 10 * 36 - 160, 8, i / 10 * 36 - 160);
            solid(pos, [6, 16, 6], Primitive3d::Box);
        }
        let [(skipped, less), (whole, more)] = both(&mut cap, &list);
        assert!(skipped == whole, "turn {turn}");
        assert_eq!(more.shadow_draws, 101);
        drawn.push(less.shadow_draws);
    }
    // Some of the views look over most of the posts.
    drawn.sort_unstable();
    assert!(
        drawn[0] < 30 && drawn[12] < 70,
        "{drawn:?} drawn into the map"
    );
}
