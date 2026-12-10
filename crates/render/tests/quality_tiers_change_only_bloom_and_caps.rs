//! Conformance test 30 of the render contract: the quality tier each backend and OS starts at (Fixed rule 16), and
//! that `Reduced` changes only bloom and the target side cap. Every other pass draws the same bytes on both tiers.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{PostPass, PostStage, Quality, RenderPlan, TargetDesc, TargetId};
use game::{Color, DrawItem, DrawList, Rgba, View};
use render::capture::Capturer;
use render::compose::{FrameReport, GameFrame, backend_kind};
use render::plan::{BackendKind, DeviceCaps, PlanWarning, default_quality};
use render::readback::RgbaImage;

fn caps(backend: wgpu::Backend) -> DeviceCaps {
    DeviceCaps {
        max_texture_side: 8192,
        float_render: true,
        backend: backend_kind(backend),
    }
}

#[test]
fn each_backend_maps_to_its_kind() {
    use wgpu::Backend as B;
    let pairs = [
        (B::Metal, BackendKind::Metal),
        (B::Vulkan, BackendKind::Vulkan),
        (B::Dx12, BackendKind::Dx12),
        (B::Gl, BackendKind::Gl),
        (B::BrowserWebGpu, BackendKind::BrowserWebGpu),
        (B::Noop, BackendKind::Other),
    ];
    for (backend, kind) in pairs {
        assert_eq!(backend_kind(backend), kind, "{backend:?}");
    }
}

#[test]
fn desktop_and_webgpu_start_full_webgl2_and_ios_reduced() {
    use wgpu::Backend as B;
    let table = [
        (B::Metal, "macos", Quality::Full),
        (B::Vulkan, "linux", Quality::Full),
        (B::Vulkan, "windows", Quality::Full),
        (B::Dx12, "windows", Quality::Full),
        (B::BrowserWebGpu, "unknown", Quality::Full),
        (B::Gl, "unknown", Quality::Reduced),
        (B::Metal, "ios", Quality::Reduced),
    ];
    for (backend, os, quality) in table {
        assert_eq!(
            default_quality(&caps(backend), os),
            quality,
            "{backend:?} on {os}"
        );
    }
}

const SIZE: [u32; 2] = [320, 180];

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn rect(x: i32, y: i32, hx: i32, hy: i32, color: Color) -> DrawItem {
    DrawItem::Rect {
        center: pos(x, y),
        half: Vec2Fx::new(Fx::from_int(hx), Fx::from_int(hy)),
        color,
    }
}

fn view() -> View {
    View {
        center: pos(0, 0),
        half_height: Fx::from_int(9),
    }
}

/// Bright shapes on a dark ground, which bloom spreads.
fn scene() -> DrawList {
    let mut list = DrawList::default();
    list.push(1, false, rect(-6, 0, 3, 2, Color::White));
    list.push(2, false, rect(5, 3, 2, 2, Color::Yellow));
    list.push(3, false, rect(4, -4, 1, 1, Color::Cyan));
    list
}

/// Every single-pass built-in on the World stage and a target wider than the Reduced cap; bloom first with `bloom`.
fn plan(bloom: bool) -> RenderPlan {
    let mut plan = RenderPlan::default();
    let wide = TargetDesc::new([3000, 40], view()).clear(Rgba::rgb(0, 0, 255));
    plan.target(TargetId(0), wide);
    if bloom {
        let bloom = PostPass::Bloom {
            threshold: 128,
            intensity: Fx::from_int(1),
            radius: 128,
        };
        plan.post(PostStage::World, bloom);
    }
    let passes = [
        PostPass::Grade {
            exposure: Fx::ratio(1, 4),
            contrast: Fx::ratio(9, 8),
            saturation: Fx::ratio(3, 4),
            tint: Rgba::rgb(255, 240, 220),
        },
        PostPass::Chromatic {
            offset: Fx::from_int(1),
        },
        PostPass::Vignette {
            strength: 160,
            radius: Fx::ratio(3, 4),
            color: Rgba::rgb(0, 0, 0),
        },
        PostPass::Crt {
            curvature: Fx::ratio(1, 4),
            scanlines: 100,
            mask: 60,
        },
    ];
    for p in passes {
        plan.post(PostStage::World, p);
    }
    plan.post(PostStage::Final, PostPass::Pixelate { cell: 2 });
    plan
}

fn capture(quality: Quality, plan: &RenderPlan) -> (RgbaImage, FrameReport) {
    let mut capturer = Capturer::with_shaders(&[], Some(quality)).expect("gpu");
    let list = scene();
    let frame = GameFrame::still(&list, plan, view(), Some(Color::Dim), 255, 30, 60);
    capturer.capture_frame(&frame, SIZE).expect("capture")
}

#[test]
fn reduced_changes_only_bloom_and_the_target_cap() {
    let clamped = PlanWarning::TargetClamped {
        target: TargetId(0),
        from: [3000, 40],
        to: [2048, 40],
    };
    let plain = plan(false);
    let (full, full_report) = capture(Quality::Full, &plain);
    let (reduced, reduced_report) = capture(Quality::Reduced, &plain);
    assert!(full_report.warnings.is_empty(), "{full_report:?}");
    assert_eq!(reduced_report.warnings, vec![clamped.clone()]);
    assert!(full_report.fallbacks.is_empty() && reduced_report.fallbacks.is_empty());
    assert!(
        full == reduced,
        "without bloom both tiers draw the same bytes"
    );

    let bloomed = plan(true);
    let (full_bloom, _) = capture(Quality::Full, &bloomed);
    let (reduced_bloom, report) = capture(Quality::Reduced, &bloomed);
    assert_eq!(report.warnings, vec![clamped]);
    assert!(full_bloom != full, "bloom spreads the bright shapes");
    assert!(
        full_bloom != reduced_bloom,
        "the tiers draw bloom at different sizes"
    );
}
