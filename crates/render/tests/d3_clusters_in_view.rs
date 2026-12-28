//! Clusters out of view are left out, and the diagnostic pictures and messages know about clusters.

mod support {
    pub mod packed_ball;
}

use fixed::Fx;
use game::DrawList;
use game::d3::{DrawList3d, Lighting3d, Shading3d};
use render::capture::{CapturePass3d, Capturer};
use render::d3::Renderer3d;
use render::gpu::Gpu;
use render::pipeline::OFFSCREEN_FORMAT;
use support::packed_ball::{BALLS, FULL, SIZE, alone, at, camera, draw, item, plain, views};

/// Which pixels show the ball.
fn covered(cap: &mut Capturer, list: &DrawList3d) -> Vec<bool> {
    let pass = CapturePass3d::ObjectId;
    let ids = cap.capture_pass_3d(list, &DrawList::default(), SIZE, pass);
    let pixels = ids.unwrap().pixels;
    pixels.chunks_exact(4).map(|p| p[..3] != [0; 3]).collect()
}

/// The pixels that are set in `mask` with all those up to `by` away.
fn inner(mask: &[bool], by: i32) -> Vec<usize> {
    let [w, h] = SIZE.map(|v| v as i32);
    let set = |x: i32, y: i32| {
        let inside = (0..w).contains(&x) && (0..h).contains(&y);
        !inside || mask[(y * w + x) as usize]
    };
    let all = (0..w * h).filter(|p| {
        let (x, y) = (p % w, p / w);
        (-by..=by).all(|dy| (-by..=by).all(|dx| set(x + dx, y + dy)))
    });
    all.map(|p| p as usize).collect()
}

fn no_holes(cap: &mut Capturer) {
    let [clusters, full, _] = *BALLS;
    let (mut fewest, mut seen) = (u64::MAX, 0);
    for (i, camera) in views().into_iter().enumerate() {
        let [cut, whole] = [clusters, full].map(|m| alone(m, camera, Shading3d::Unlit));
        let [a, b] = [&cut, &whole].map(|list| covered(cap, list));
        // The outline may move by a pixel, and nothing else.
        assert!(inner(&b, 1).iter().all(|&p| a[p]), "view {i}: a hole");
        assert!(inner(&a, 1).iter().all(|&p| b[p]), "view {i}: too large");
        seen += b.iter().filter(|c| **c).count();
        let [(_, less), (_, more)] = [&cut, &whole].map(|list| draw(cap, list));
        assert!(less.triangles <= more.triangles, "view {i}");
        assert_eq!(more.triangles, FULL, "view {i}");
        fewest = fewest.min(less.triangles);
    }
    assert!(seen > 100_000, "{seen}");
    assert!(fewest < FULL / 50, "{fewest} of {FULL}");
}

#[test]
fn a_ball_in_clusters_has_no_holes() {
    no_holes(&mut Capturer::new().unwrap());
}

/// OpenGL ES 3.0 is the nearest thing to WebGL2 outside a browser. Skipped where there is none.
#[test]
fn a_ball_in_clusters_has_no_holes_with_opengl_es() {
    match Gpu::new_gles() {
        Ok(gpu) => no_holes(&mut Capturer::with_gpu(gpu)),
        Err(e) => eprintln!("a_ball_in_clusters_has_no_holes_with_opengl_es: skipped: {e:#}"),
    }
}

#[test]
fn leaving_out_clusters_out_of_view_changes_nothing() {
    let mut cap = Capturer::new().unwrap();
    let mut fewer = [0; 2];
    for (i, camera) in views().into_iter().enumerate() {
        for lighting in [None, Some(Lighting3d::default())] {
            let mut list = alone(BALLS[0], camera, Shading3d::Pbr);
            if let Some(lighting) = lighting {
                list.set_lighting(lighting);
            }
            // One beside it that is partly in view, and a large one under both.
            let more = |list: &mut DrawList3d, pos, scale| {
                list.push(3, item(BALLS[0], pos, scale, plain(Shading3d::Pbr)));
            };
            more(&mut list, at(180, 30, -60), Fx::ONE);
            more(&mut list, at(0, -1130, 0), Fx::from_int(10));
            let [(skipped, less), (whole, all)] = [false, true].map(|unseen| {
                cap.composer().d3_mut().draw_unseen(unseen);
                draw(&mut cap, &list)
            });
            assert!(skipped == whole, "view {i}, {lighting:?}");
            fewer[0] += usize::from(less.triangles < all.triangles);
            fewer[1] += usize::from(less.shadow_triangles < all.shadow_triangles);
        }
    }
    assert!(
        fewer[0] > 30 && fewer[1] > 10,
        "{fewer:?} pictures drew less"
    );
}

/// The browser has no stderr, so the composer passes such messages on.
#[test]
fn damaged_clusters_are_named_once() {
    let gpu = Gpu::new_headless().unwrap();
    let mut renderer = Renderer3d::new(&gpu, OFFSCREEN_FORMAT);
    let [clusters, full, damaged] = *BALLS;
    for mesh in [clusters, full, damaged, damaged] {
        assert!(renderer.ensure_model(&gpu, mesh).is_some());
    }
    let messages = renderer.take_model_messages();
    assert!(
        matches!(&messages[..], [m] if m.contains("model 0") && m.contains("damaged clusters")),
        "{messages:?}"
    );
    assert!(renderer.take_model_messages().is_empty());
}

#[test]
fn every_diagnostic_picture_shows_the_clusters() {
    let mut cap = Capturer::new().unwrap();
    let [clusters, full, _] = *BALLS;
    let near = camera([40, 30, 160], [0, 0, 0], 60);
    for pass in [
        CapturePass3d::Depth,
        CapturePass3d::WorldNormal,
        CapturePass3d::Wireframe,
    ] {
        let [a, b] = [clusters, full].map(|m| {
            let list = alone(m, near, Shading3d::Pbr);
            cap.capture_pass_3d(&list, &DrawList::default(), SIZE, pass)
                .unwrap()
                .pixels
        });
        if pass == CapturePass3d::Wireframe {
            assert!(a == b, "the lines are those of the full mesh");
            continue;
        }
        let far = a
            .iter()
            .zip(&b)
            .filter(|(a, b)| a.abs_diff(**b) > 24)
            .count();
        assert!(far * 60 < a.len(), "{pass:?}: {far} of {}", a.len());
    }
}
