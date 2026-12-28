//! The renderer counts what it draws into the picture and into the shadow map.

mod support {
    pub mod every_kind;
}

use fixed::{Angle, Fx, Vec3Fx, WorldPos3};
use game::d3::{Camera3d, DrawItem3d, DrawList3d, Light3dKind, Projection3d};
use game::{Color, DrawList};
use render::capture::Capturer;
use render::d3::ViewStats3d;
use support::every_kind::{KINDS, Things, at};

const SIZE: [u32; 2] = [120, 80];

/// What it takes to draw the things of these kinds, all of them in view.
fn cost(cap: &mut Capturer, things: &Things, kinds: &[usize], shadows: bool) -> ViewStats3d {
    let mut list = DrawList3d::new();
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(50),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(60),
    };
    let eye = at(0, 0, 120);
    list.set_camera(Camera3d::look_at(
        eye,
        WorldPos3::ORIGIN,
        Vec3Fx::Y,
        projection,
    ));
    let kind = Light3dKind::Directional {
        direction: Vec3Fx::new(Fx::ZERO, Fx::ratio(-1, 4), Fx::from_int(-1)),
    };
    let sun = DrawItem3d::Light {
        kind,
        color: Color::White,
        intensity: Fx::ONE,
        shadows,
    };
    list.push(1, sun);
    kinds.iter().for_each(|&i| things.push(&mut list, i));
    cap.capture_3d(&list, &DrawList::default(), SIZE).unwrap();
    cap.composer().d3().view_stats()
}

#[test]
fn every_kind_is_counted() {
    let mut cap = Capturer::new().unwrap();
    let things = Things::new();
    let (mut draws, mut triangles, mut shadows) = (0, 0, 0);
    for (i, name) in KINDS.iter().enumerate() {
        let one = cost(&mut cap, &things, &[i], true);
        // Clouds of splats and lines are not counted.
        assert_eq!(one.draws, u32::from(i < 13), "{name}");
        match i {
            0..3 => assert_eq!(one.triangles, 12, "{name}"),
            3..8 | 10..13 => assert_eq!(one.triangles, 2, "{name}"),
            8 | 9 => assert!(one.triangles >= 8, "{name}: {}", one.triangles),
            _ => assert_eq!(one.triangles, 0, "{name}"),
        }
        // Shapes cast even when they are see-through, and models do not. The billboards here were told not to.
        let casts = i < 10 && i != 5;
        assert_eq!(one.shadow_draws, u32::from(casts), "{name}");
        let cast = if casts { one.triangles } else { 0 };
        assert_eq!(one.shadow_triangles, cast, "{name}");
        draws += one.draws;
        triangles += one.triangles;
        shadows += one.shadow_draws;
    }
    let every: Vec<usize> = (0..KINDS.len()).collect();
    let all = cost(&mut cap, &things, &every, true);
    assert_eq!(
        (all.draws, all.triangles, all.shadow_draws),
        (draws, triangles, shadows)
    );
}

#[test]
fn without_shadows_nothing_goes_into_the_map() {
    let mut cap = Capturer::new().unwrap();
    let all = cost(&mut cap, &Things::new(), &[0, 3, 7, 8], false);
    assert_eq!((all.draws, all.shadow_draws), (4, 0));
    assert_eq!(all.shadow_triangles, 0);
}
