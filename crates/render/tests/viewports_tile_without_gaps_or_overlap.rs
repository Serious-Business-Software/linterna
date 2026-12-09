//! Conformance test 4 of the render contract: viewports share edges, so tiles cover every pixel exactly once.

use fixed::{Fx, WorldPos};
use game::View;
use game::render::{CameraDesc, CameraId, PostPass, Quality, RenderPlan, Viewport};
use render::plan::{BackendKind, DeviceCaps, Pass, PlanWarning, resolve};

const CAPS: DeviceCaps = DeviceCaps {
    max_texture_side: 8192,
    float_render: true,
    backend: BackendKind::Metal,
};

fn view() -> View {
    View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: Fx::from_int(9),
    }
}

fn third(i: i32) -> (Fx, Fx) {
    let r = Fx::ratio(1, 3);
    let start = Fx(r.0 * i);
    let len = if i == 2 { Fx(Fx::ONE.0 - 2 * r.0) } else { r };
    (start, len)
}

fn tilings() -> Vec<(&'static str, Vec<Viewport>)> {
    let cols = (0..3)
        .map(third)
        .map(|(x, w)| Viewport::new(x, Fx::ZERO, w, Fx::ONE));
    let rows = (0..3)
        .map(third)
        .map(|(y, h)| Viewport::new(Fx::ZERO, y, Fx::ONE, h));
    vec![
        ("full", vec![Viewport::FULL]),
        ("columns", vec![Viewport::LEFT_HALF, Viewport::RIGHT_HALF]),
        ("rows", vec![Viewport::TOP_HALF, Viewport::BOTTOM_HALF]),
        ("thirds across", cols.collect()),
        ("thirds down", rows.collect()),
        ("quadrants", (0..4).map(Viewport::quadrant).collect()),
    ]
}

/// How many cameras draw each pixel of the scene, and the warnings.
fn coverage(viewports: &[Viewport], size: [u32; 2]) -> (Vec<u32>, Vec<PlanWarning>) {
    let mut plan = RenderPlan::default();
    for (i, v) in viewports.iter().enumerate() {
        plan.camera(CameraId(i as u8), CameraDesc::new(view()).viewport(*v));
    }
    let (resolved, warnings) = resolve(&plan, size, &CAPS, Quality::Full);
    let mut count = vec![0; (size[0] * size[1]) as usize];
    for pass in resolved.passes() {
        if let Pass::Camera { rect, .. } = pass {
            for y in rect[1]..rect[1] + rect[3] {
                for x in rect[0]..rect[0] + rect[2] {
                    count[(y * size[0] + x) as usize] += 1;
                }
            }
        }
    }
    (count, warnings)
}

#[test]
fn viewports_tile_without_gaps_or_overlap() {
    for size in [[1279, 719], [1280, 720], [1, 1], [3, 2], [2, 3], [7, 1]] {
        for (name, tiles) in tilings() {
            let (count, warnings) = coverage(&tiles, size);
            assert!(
                count.iter().all(|&c| c == 1),
                "{name} at {size:?}: {count:?}"
            );
            for w in &warnings {
                assert!(
                    matches!(w, PlanWarning::EmptyViewport(_)),
                    "{name} at {size:?}: {w:?}"
                );
            }
        }
    }
}

#[test]
fn halves_split_odd_sizes_at_the_floor() {
    let rects = |size| {
        let mut plan = RenderPlan::default();
        plan.camera(
            CameraId(0),
            CameraDesc::new(view()).viewport(Viewport::LEFT_HALF),
        );
        plan.camera(
            CameraId(1),
            CameraDesc::new(view()).viewport(Viewport::RIGHT_HALF),
        );
        let (resolved, _) = resolve(&plan, size, &CAPS, Quality::Full);
        let rects: Vec<[u32; 4]> = resolved
            .passes()
            .iter()
            .filter_map(|p| match p {
                Pass::Camera { rect, .. } => Some(*rect),
                _ => None,
            })
            .collect();
        rects
    };
    assert_eq!(
        rects([1279, 719]),
        vec![[0, 0, 639, 719], [639, 0, 640, 719]]
    );
    assert_eq!(rects([1, 1]), vec![[0, 0, 1, 1]]);
}

#[test]
fn viewports_clamp_to_the_scene() {
    let wild = Viewport::new(Fx::from_int(-2), Fx(-1), Fx::from_int(9), Fx::from_int(9));
    let (count, warnings) = coverage(&[wild], [33, 17]);
    assert!(count.iter().all(|&c| c == 1));
    assert!(warnings.is_empty());
    let late = Viewport::new(Fx::ratio(3, 4), Fx::ZERO, Fx::ONE, Fx::ONE);
    let mut plan = RenderPlan::default();
    plan.camera(CameraId(0), CameraDesc::new(view()).viewport(late));
    let (resolved, _) = resolve(&plan, [100, 10], &CAPS, Quality::Full);
    assert!(matches!(
        resolved.passes()[0],
        Pass::Camera {
            rect: [75, 0, 25, 10],
            ..
        }
    ));
}

#[test]
fn an_empty_viewport_skips_its_camera_and_its_passes() {
    let mut plan = RenderPlan::default();
    let empty = Viewport::new(Fx::ZERO, Fx::ZERO, Fx::ZERO, Fx::ONE);
    let pixelate = PostPass::Pixelate { cell: 2 };
    plan.camera(
        CameraId(1),
        CameraDesc::new(view()).viewport(empty).post(pixelate),
    );
    plan.camera(CameraId(2), CameraDesc::new(view()));
    let (resolved, warnings) = resolve(&plan, [64, 36], &CAPS, Quality::Full);
    assert_eq!(warnings, vec![PlanWarning::EmptyViewport(CameraId(1))]);
    let cams: Vec<_> = resolved
        .passes()
        .iter()
        .filter(|p| matches!(p, Pass::Camera { .. } | Pass::Post { .. }))
        .collect();
    assert_eq!(cams.len(), 1);
    assert!(matches!(
        cams[0],
        Pass::Camera {
            id: Some(CameraId(2)),
            ..
        }
    ));
}
