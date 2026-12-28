//! A large mesh is drawn with the detail that each place needs, and it looks like the full mesh.

mod support {
    pub mod packed_ball;
}

use fixed::Fx;
use game::d3::{AlphaMode3d, Camera3d, DrawList3d, Lighting3d, Material3d, Shading3d};
use game::render::Viewport;
use game::{Color, Rgba};
use render::capture::Capturer;
use support::packed_ball::{BALLS, FULL, SIZE, alone, at, camera, draw, item, views};

#[test]
fn it_looks_like_the_full_mesh() {
    let mut cap = Capturer::new().unwrap();
    let [clusters, full, _] = *BALLS;
    for (i, camera) in views().into_iter().enumerate() {
        for lighting in [None, Some(Lighting3d::default())] {
            let [a, b] = [clusters, full].map(|m| {
                let mut list = alone(m, camera, Shading3d::Pbr);
                if let Some(lighting) = lighting {
                    list.set_lighting(lighting);
                }
                draw(&mut cap, &list).0
            });
            let off: Vec<u8> = a.iter().zip(&b).map(|(a, b)| a.abs_diff(*b)).collect();
            let far = off.iter().filter(|&&d| d > 24).count();
            // Only the outline and the edges of shadows.
            assert!(
                far * 60 < off.len(),
                "view {i}, {lighting:?}: {far} of {}",
                off.len()
            );
        }
    }
}

#[test]
fn detail_differs_across_one_mesh() {
    let mut cap = Capturer::new().unwrap();
    // The clusters out of view count too, so the numbers are of the whole ball.
    cap.composer().d3_mut().draw_unseen(true);
    let mut triangles = |z| {
        let list = alone(BALLS[0], camera([0, 0, z], [0, 0, 0], 60), Shading3d::Pbr);
        draw(&mut cap, &list).1.triangles
    };
    let [touching, near, far] = [105, 200, 1000].map(&mut triangles);
    // Next to the camera it has all its detail, which the far side does not need.
    assert!(
        near > far * 3 && touching > near,
        "{touching}, {near}, {far}"
    );
    assert!(touching < FULL * 9 / 10, "{touching} of {FULL}");
}

#[test]
fn each_camera_picks_its_own_detail() {
    let mut cap = Capturer::new().unwrap();
    let half = |x, c: Camera3d| Camera3d {
        viewport: Viewport {
            x: Fx::ratio(x, 2),
            y: Fx::ZERO,
            w: Fx::ratio(1, 2),
            h: Fx::ONE,
        },
        ..c
    };
    let [near, far] = [160, 3000].map(|z| camera([0, 0, z], [0, 0, 0], 60));
    let mut split = alone(BALLS[0], half(0, near), Shading3d::Pbr);
    split.add_camera(half(1, far));
    let (both, stats) = draw(&mut cap, &split);
    // Each half is as it is when the other half looks at the same.
    let mut sum = 0;
    for (side, c) in [near, far].into_iter().enumerate() {
        let mut list = alone(BALLS[0], half(0, c), Shading3d::Pbr);
        list.add_camera(half(1, c));
        let (picture, stats) = draw(&mut cap, &list);
        sum += stats.triangles / 2;
        let w = SIZE[0] as usize * 4;
        for (a, b) in both.chunks_exact(w).zip(picture.chunks_exact(w)) {
            let part = side * w / 2..(side + 1) * w / 2;
            assert!(a[part.clone()] == b[part], "side {side}");
        }
    }
    assert_eq!(stats.triangles, sum);
}

#[test]
fn what_was_drawn_before_does_not_matter() {
    let list = |camera| alone(BALLS[0], camera, Shading3d::Pbr);
    let all: Vec<_> = views().into_iter().step_by(4).collect();
    let mut cap = Capturer::new().unwrap();
    let forward: Vec<_> = all.iter().map(|&c| draw(&mut cap, &list(c))).collect();
    let back: Vec<_> = all
        .iter()
        .rev()
        .map(|&c| draw(&mut cap, &list(c)))
        .collect();
    assert!(forward.iter().eq(back.iter().rev()));
}

#[test]
fn damaged_clusters_and_see_through_materials_draw_the_full_mesh() {
    let mut cap = Capturer::new().unwrap();
    let far = camera([0, 0, 2000], [0, 0, 0], 60);
    let [clusters, full, damaged] = *BALLS;
    let [a, b] = [damaged, full].map(|m| draw(&mut cap, &alone(m, far, Shading3d::Pbr)));
    assert!(a == b);
    assert_eq!(a.1.triangles, FULL);
    let glass = Material3d {
        alpha_mode: AlphaMode3d::Blend,
        ..Material3d::pbr(Color::Rgba(Rgba::new(230, 230, 230, 120)))
    };
    let mut list = DrawList3d::new();
    list.set_camera(far);
    list.push(2, item(clusters, at(0, 0, 0), Fx::ONE, glass));
    assert_eq!(draw(&mut cap, &list).1.triangles, FULL);
}
