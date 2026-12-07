//! Conformance test 7 of the render contract: over a limit, the highest ids and the last passes are dropped
//! first, each with one warning, always in the same order, and each warning prints once.

use fixed::{Fx, WorldPos};
use game::View;
use game::render::{
    CameraDesc, CameraId, PostPass, PostStage, Quality, RenderPlan, TargetDesc, TargetId,
};
use render::plan::{
    BackendKind, DeviceCaps, Pass, PlanWarning, TARGET_POOL_BYTES, WarnOnce, default_quality,
    resolve,
};

fn caps(max_texture_side: u32, backend: BackendKind) -> DeviceCaps {
    DeviceCaps {
        max_texture_side,
        float_render: true,
        backend,
    }
}

fn view() -> View {
    View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: Fx::from_int(9),
    }
}

fn target_sizes(plan: &RenderPlan, caps: &DeviceCaps, quality: Quality) -> Vec<(u16, [u32; 2])> {
    let (resolved, _) = resolve(plan, [1280, 720], caps, quality);
    resolved
        .passes()
        .iter()
        .filter_map(|p| match p {
            Pass::Target { id, size, .. } => Some((id.0, *size)),
            _ => None,
        })
        .collect()
}

/// Five cameras, ten targets (inserted out of order, one oversize), and ten passes in every chain.
fn crowded() -> RenderPlan {
    let mut plan = RenderPlan::default();
    let pixelate = |cell| PostPass::Pixelate { cell };
    for id in [4, 0, 3, 1, 2] {
        plan.camera(CameraId(id), CameraDesc::new(view()));
    }
    for id in [9u16, 2, 7, 0, 5, 8, 1, 6, 3, 4] {
        let size = if id == 1 { [9000, 64] } else { [64, 64] };
        let mut desc = TargetDesc::new(size, view());
        if id == 0 {
            for cell in 0..5 {
                desc = desc.post(pixelate(cell));
            }
        }
        plan.target(TargetId(id), desc);
    }
    for cell in 0..9 {
        plan.post(PostStage::World, pixelate(cell));
        plan.post(PostStage::Final, pixelate(cell));
    }
    plan
}

#[test]
fn limits_drop_in_a_fixed_order() {
    let caps = caps(16384, BackendKind::Metal);
    let (resolved, warnings) = resolve(&crowded(), [1280, 720], &caps, Quality::Full);
    let dropped = |stage: &str, index| PlanWarning::PassDropped {
        stage: stage.to_string(),
        index,
    };
    assert_eq!(
        warnings,
        vec![
            PlanWarning::TargetDropped(TargetId(8)),
            PlanWarning::TargetDropped(TargetId(9)),
            PlanWarning::TargetClamped {
                target: TargetId(1),
                from: [9000, 64],
                to: [4096, 64],
            },
            dropped("target 0", 4),
            PlanWarning::CameraDropped(CameraId(4)),
            dropped("world", 8),
            dropped("final", 8),
        ]
    );
    let ids: Vec<u16> = target_sizes(&crowded(), &caps, Quality::Full)
        .iter()
        .map(|t| t.0)
        .collect();
    assert_eq!(ids, (0..8).collect::<Vec<_>>());
    let cams = resolved
        .passes()
        .iter()
        .filter(|p| matches!(p, Pass::Camera { .. }))
        .count();
    assert_eq!(cams, 4);
    assert!(resolved.has_target(TargetId(7)) && !resolved.has_target(TargetId(8)));
    // The same plan resolves to the same passes and warnings every time.
    assert_eq!(
        resolve(&crowded(), [1280, 720], &caps, Quality::Full),
        (resolved, warnings)
    );
}

#[test]
fn sides_clamp_to_the_device_and_the_reduced_tier() {
    let mut plan = RenderPlan::default();
    plan.target(TargetId(0), TargetDesc::new([3000, 5000], view()));
    plan.target(TargetId(1), TargetDesc::new([0, 16], view()));
    let full = target_sizes(&plan, &caps(16384, BackendKind::Vulkan), Quality::Full);
    assert_eq!(full, vec![(0, [3000, 4096]), (1, [1, 16])]);
    let small = target_sizes(&plan, &caps(1000, BackendKind::Vulkan), Quality::Full);
    assert_eq!(small, vec![(0, [1000, 1000]), (1, [1, 16])]);
    let reduced = target_sizes(&plan, &caps(16384, BackendKind::Vulkan), Quality::Reduced);
    assert_eq!(reduced, vec![(0, [2048, 2048]), (1, [1, 16])]);
    let (_, warnings) = resolve(
        &plan,
        [64, 36],
        &caps(16384, BackendKind::Vulkan),
        Quality::Reduced,
    );
    assert_eq!(
        warnings,
        vec![
            PlanWarning::TargetClamped {
                target: TargetId(0),
                from: [3000, 5000],
                to: [2048, 2048],
            },
            PlanWarning::TargetClamped {
                target: TargetId(1),
                from: [0, 16],
                to: [1, 16],
            },
        ]
    );
}

#[test]
fn a_full_pool_drops_the_highest_ids_first() {
    assert_eq!(TARGET_POOL_BYTES, 64 << 20);
    let mut plan = RenderPlan::default();
    for id in 0..8 {
        plan.target(TargetId(id), TargetDesc::new([2048, 2048], view()));
    }
    let caps = caps(8192, BackendKind::Dx12);
    let (resolved, warnings) = resolve(&plan, [64, 36], &caps, Quality::Full);
    let full: Vec<_> = (4..8)
        .rev()
        .map(|id| PlanWarning::PoolFull(TargetId(id)))
        .collect();
    assert_eq!(warnings, full);
    let kept: Vec<u16> = target_sizes(&plan, &caps, Quality::Full)
        .iter()
        .map(|t| t.0)
        .collect();
    assert_eq!(kept, vec![0, 1, 2, 3]);
    assert!(resolved.has_target(TargetId(3)) && !resolved.has_target(TargetId(4)));
}

#[test]
fn each_warning_prints_once() {
    let caps = caps(16384, BackendKind::Metal);
    let mut once = WarnOnce::default();
    let (_, first) = resolve(&crowded(), [1280, 720], &caps, Quality::Full);
    assert!(first.iter().all(|w| once.first(w)));
    let (_, again) = resolve(&crowded(), [1280, 720], &caps, Quality::Full);
    assert_eq!(again, first);
    assert!(again.iter().all(|w| !once.first(w)));
    assert!(once.first(&PlanWarning::CameraDropped(CameraId(9))));
}

#[test]
fn tiers_default_by_backend_and_os() {
    let full = [BackendKind::Metal, BackendKind::Vulkan, BackendKind::Dx12];
    for backend in full
        .into_iter()
        .chain([BackendKind::BrowserWebGpu, BackendKind::Other])
    {
        assert_eq!(
            default_quality(&caps(8192, backend), "macos"),
            Quality::Full
        );
    }
    assert_eq!(
        default_quality(&caps(8192, BackendKind::Gl), "linux"),
        Quality::Reduced
    );
    assert_eq!(
        default_quality(&caps(8192, BackendKind::Metal), "ios"),
        Quality::Reduced
    );
}
