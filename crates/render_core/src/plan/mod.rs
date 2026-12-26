//! Resolves a game's `RenderPlan` on the CPU into an ordered list of GPU passes with whole-pixel rectangles, with
//! warnings for anything dropped, clamped or not drawable (render contract, Fixed rules 5 to 9 and 13).

mod describe;
mod pointer;
mod select;
pub mod uniforms;

pub use describe::{pass_text, scale_name};
pub use pointer::{listener_camera, listener_camera_in, pointer_camera, pointer_camera_in};
pub use select::{
    frame_runs, items, kind_name, lights, lights_in, occluders, takes_material, target_lists,
};

use crate::draw_list::{camera_for_view, camera_for_view_in};
use crate::present::Camera;
use game::Rgba;
use game::View;
use game::render::{
    CameraId, Filter, HudResolution, LayerRange, MaterialId, PostPass, PostStage, Quality,
    RenderPlan, Resolution, Scale, TargetContent, TargetId,
};

pub const MAX_CAMERAS: usize = 4;
/// Post passes in each main stage.
pub const MAX_STAGE_PASSES: usize = 8;
/// Post passes per camera and per target.
pub const MAX_OWN_PASSES: usize = 4;
pub const MAX_TARGETS: usize = 8;
pub const MAX_TARGET_SIDE: u32 = 4096;
pub const REDUCED_TARGET_SIDE: u32 = 2048;
/// Target texture memory, counted at 4 bytes per pixel: 64 MiB, or 32 MiB on the web, iOS and Android.
pub const TARGET_POOL_BYTES: u64 = if cfg!(any(
    target_arch = "wasm32",
    target_os = "ios",
    target_os = "android"
)) {
    32 << 20
} else {
    64 << 20
};

/// What the device can do, as far as plan resolution cares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceCaps {
    pub max_texture_side: u32,
    pub float_render: bool,
    pub backend: BackendKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackendKind {
    Metal,
    Vulkan,
    Dx12,
    Gl,
    BrowserWebGpu,
    Other,
}

/// Something in a plan that was dropped, clamped or could not be drawn. Never an error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanWarning {
    CameraDropped(CameraId),
    TargetDropped(TargetId),
    PassDropped {
        stage: String,
        index: usize,
    },
    TargetClamped {
        target: TargetId,
        from: [u16; 2],
        to: [u16; 2],
    },
    TargetNotLower {
        drawn_in: Option<TargetId>,
        target: TargetId,
    },
    TargetMissing(TargetId),
    EmptyViewport(CameraId),
    PoolFull(TargetId),
    MaterialIgnored {
        material: &'static str,
        item: &'static str,
    },
    /// A material past the 32 one frame may draw; its items draw plainly.
    MaterialDropped(MaterialId),
}

/// Whose post passes a `Pass::Post` belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    Target(TargetId),
    Camera(CameraId),
    World,
    Final,
}

/// One GPU pass. Rectangles are `[x, y, w, h]` in whole pixels of the texture the pass draws into.
#[derive(Clone, Debug, PartialEq)]
pub enum Pass {
    /// Renders target `id` into its own texture of `size` pixels, cleared to `clear`, then its lighting.
    Target {
        id: TargetId,
        size: [u32; 2],
        view: View,
        content: TargetContent,
        ambient: Option<u8>,
        clear: Rgba,
        filter: Filter,
    },
    /// Draws the world through a camera into `rect` of the scene, then its lighting. `id` and `view` are `None`
    /// for the implicit camera of a plan without cameras, which uses `Game::view`.
    Camera {
        id: Option<CameraId>,
        rect: [u32; 4],
        view: Option<View>,
        layers: LayerRange,
        ambient: Option<u8>,
        clear: Option<Rgba>,
    },
    /// Pass `index` of `owner`'s chain over `area`.
    Post {
        owner: Owner,
        index: usize,
        pass: PostPass,
        area: [u32; 4],
    },
    /// Screen items, once, in `rect` (a 16:9 letterbox).
    Screen { rect: [u32; 4] },
    /// The fixed resolution scene of `from` pixels drawn nearest into `rect` of the output; `rect` is centred, so
    /// its offsets are negative when the output is smaller than the scene.
    Upscale {
        from: [u32; 2],
        rect: [i64; 4],
        scale: Scale,
    },
    /// The copy into the window surface or the readback.
    Output { size: [u32; 2] },
}

impl Pass {
    /// The camera a world-drawing pass projects through: the camera's view (or `game_view` for the implicit
    /// camera) at the aspect of its own rectangle, or a target's view at the aspect of its size.
    pub fn projection(&self, game_view: &View) -> Option<Camera> {
        self.projection_in(game_view, [0.0; 4])
    }

    /// `projection` on a screen whose edges are partly covered: the implicit camera fits `game_view` inside the
    /// safe part of its rectangle, `safe` being the covered fraction at the left, top, right and bottom, as
    /// `camera_for_view_in` does. A camera the plan declares, and a target, keep their own view as it is.
    pub fn projection_in(&self, game_view: &View, safe: [f32; 4]) -> Option<Camera> {
        let aspect = |w: u32, h: u32| w as f32 / h as f32;
        match self {
            Pass::Camera {
                rect, view: None, ..
            } => Some(camera_for_view_in(
                game_view,
                aspect(rect[2], rect[3]),
                safe,
            )),
            Pass::Camera {
                rect,
                view: Some(view),
                ..
            } => Some(camera_for_view(view, aspect(rect[2], rect[3]))),
            Pass::Target { size, view, .. } => {
                Some(camera_for_view(view, aspect(size[0], size[1])))
            }
            _ => None,
        }
    }
}

/// A plan resolved for one output size and device: the scene size and the passes in the order they run.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    scene: [u32; 2],
    passes: Vec<Pass>,
}

impl Resolved {
    /// The size of the scene texture: the output, or the fixed resolution.
    pub fn scene(&self) -> [u32; 2] {
        self.scene
    }

    pub fn passes(&self) -> &[Pass] {
        &self.passes
    }

    /// Whether target `id` renders this frame (declared and not dropped).
    pub fn has_target(&self, id: TargetId) -> bool {
        let renders = |p: &Pass| matches!(p, Pass::Target { id: t, .. } if *t == id);
        self.passes.iter().any(renders)
    }
}

/// `Full` on desktop and in browsers with WebGPU; `Reduced` on WebGL2 (the GL backend), iOS and Android.
pub fn default_quality(caps: &DeviceCaps, os: &str) -> Quality {
    if caps.backend == BackendKind::Gl || os == "ios" || os == "android" {
        Quality::Reduced
    } else {
        Quality::Full
    }
}

/// Remembers the warnings already reported, so each prints once for the life of a composer (Fixed rule 13).
#[derive(Clone, Debug, Default)]
pub struct WarnOnce {
    seen: Vec<PlanWarning>,
}

impl WarnOnce {
    /// Whether `warning` is new, remembering it.
    pub fn first(&mut self, warning: &PlanWarning) -> bool {
        let new = !self.seen.contains(warning);
        if new {
            self.seen.push(warning.clone());
        }
        new
    }
}

/// The passes and warnings being built.
#[derive(Default)]
struct Build {
    out: Vec<Pass>,
    warnings: Vec<PlanWarning>,
}

impl Build {
    /// Keeps the first `max` passes of `owner`'s chain over `area` and warns for the rest.
    /// The first `max` passes run and the rest are dropped with a warning, except that a scene transition's cover
    /// is always kept: each one past the limit takes the place of the last earlier pass that is not one.
    fn chain(&mut self, owner: Owner, passes: &[PostPass], max: usize, area: [u32; 4]) {
        let mut kept: Vec<bool> = (0..passes.len()).map(|i| i < max).collect();
        let is_cover = |i: usize| matches!(passes[i], PostPass::Transition { .. });
        for late in (max..passes.len()).filter(|&i| is_cover(i)) {
            if let Some(give) = (0..late).rev().find(|&i| kept[i] && !is_cover(i)) {
                (kept[give], kept[late]) = (false, true);
            }
        }
        for (index, pass) in passes.iter().enumerate() {
            if kept[index] {
                let pass = pass.clone();
                self.out.push(Pass::Post {
                    owner,
                    index,
                    pass,
                    area,
                });
            } else {
                let stage = stage_name(owner);
                self.warnings
                    .push(PlanWarning::PassDropped { stage, index });
            }
        }
    }
}

/// `world`, `final`, `camera 2` or `target 1`, as `PlanWarning::PassDropped` names a chain.
pub fn stage_name(owner: Owner) -> String {
    match owner {
        Owner::Target(t) => format!("target {}", t.0),
        Owner::Camera(c) => format!("camera {}", c.0),
        Owner::World => "world".to_string(),
        Owner::Final => "final".to_string(),
    }
}

/// Resolves `plan` for an output of `out_size` pixels (Fixed rules 5 to 9 and 13). Targets come first in ascending
/// id, then cameras in ascending id, the World stage, screen items, the Final stage and, for a fixed resolution, the upscale; the output copy is
/// last. With `HudResolution::Native` the upscale comes before screen items, and screen items and the Final stage
/// then draw at the output's size, so the Final stage still runs after the HUD (Fixed rule 11).
pub fn resolve(
    plan: &RenderPlan,
    out_size: [u32; 2],
    caps: &DeviceCaps,
    quality: Quality,
) -> (Resolved, Vec<PlanWarning>) {
    resolve_for(plan, out_size, caps, quality, &game::ScreenSetup::default())
}

/// `resolve` for the game's screen (E5 rule 5): `Pass::Screen { rect }` is the frame `setup` places in the HUD's
/// target, with the insets scaled from the output to a scene-sized HUD.
pub fn resolve_for(
    plan: &RenderPlan,
    out_size: [u32; 2],
    caps: &DeviceCaps,
    quality: Quality,
    setup: &game::ScreenSetup,
) -> (Resolved, Vec<PlanWarning>) {
    let mut b = Build::default();
    let fixed = match plan.resolution_mode() {
        Resolution::Native => None,
        Resolution::Fixed { size, scale, hud } => {
            Some((size.map(|n| u32::from(n).max(1)), scale, hud))
        }
    };
    let scene = fixed.map_or(out_size, |f| f.0);
    targets(plan, caps, quality, &mut b);
    cameras(plan, scene, &mut b);
    let world = plan.passes(PostStage::World);
    b.chain(
        Owner::World,
        world,
        MAX_STAGE_PASSES,
        [0, 0, scene[0], scene[1]],
    );
    let up = fixed.map(|(from, scale, _)| Pass::Upscale {
        from,
        rect: upscale(from, out_size, scale),
        scale,
    });
    let native_hud = matches!(fixed, Some((_, _, HudResolution::Native)));
    let hud = if native_hud { out_size } else { scene };
    if native_hud {
        b.out.extend(up.clone());
    }
    b.out.push(Pass::Screen {
        rect: setup.scaled(out_size, hud).place(hud).rect,
    });
    let last = plan.passes(PostStage::Final);
    b.chain(Owner::Final, last, MAX_STAGE_PASSES, [0, 0, hud[0], hud[1]]);
    if !native_hud {
        b.out.extend(up);
    }
    b.out.push(Pass::Output { size: out_size });
    let passes = b.out;
    (Resolved { scene, passes }, b.warnings)
}

/// Where a scene of `from` pixels lands in an output of `to` pixels (Fixed rule 9). `Integer` scales by
/// `max(1, min(floor(W / w), floor(H / h)))`; `Fit` by the largest factor that fits, flooring the scaled sides.
pub fn upscale(from: [u32; 2], to: [u32; 2], scale: Scale) -> [i64; 4] {
    let [w, h] = from.map(i64::from);
    let [ow, oh] = to.map(i64::from);
    let (rw, rh) = match scale {
        Scale::Integer => {
            let k = (ow / w).min(oh / h).max(1);
            (w * k, h * k)
        }
        Scale::Fit if ow * h <= oh * w => (ow, ow * h / w),
        Scale::Fit => (oh * w / h, oh),
    };
    [(ow - rw).div_euclid(2), (oh - rh).div_euclid(2), rw, rh]
}

fn cameras(plan: &RenderPlan, scene: [u32; 2], b: &mut Build) {
    let mut cams: Vec<_> = plan.cameras().iter().collect();
    cams.sort_by_key(|c| c.0);
    if cams.is_empty() {
        b.out.push(Pass::Camera {
            id: None,
            rect: [0, 0, scene[0], scene[1]],
            view: None,
            layers: LayerRange::ALL,
            ambient: None,
            clear: None,
        });
    }
    for (i, (id, desc)) in cams.into_iter().enumerate() {
        if i >= MAX_CAMERAS {
            b.warnings.push(PlanWarning::CameraDropped(*id));
            continue;
        }
        let Some(rect) = desc.viewport.pixels(scene) else {
            b.warnings.push(PlanWarning::EmptyViewport(*id));
            continue;
        };
        b.out.push(Pass::Camera {
            id: Some(*id),
            rect,
            view: Some(desc.view),
            layers: desc.layers,
            ambient: desc.ambient,
            clear: desc.clear,
        });
        b.chain(Owner::Camera(*id), &desc.post, MAX_OWN_PASSES, rect);
    }
}

/// Targets in ascending id: past the eighth dropped, each side clamped to the device and tier, then the highest
/// ids dropped until the pool holds the rest (Fixed rule 13).
fn targets(plan: &RenderPlan, caps: &DeviceCaps, quality: Quality, b: &mut Build) {
    let mut kept: Vec<_> = plan.targets().iter().collect();
    kept.sort_by_key(|t| t.0);
    for t in kept.iter().skip(MAX_TARGETS) {
        b.warnings.push(PlanWarning::TargetDropped(t.0));
    }
    kept.truncate(MAX_TARGETS);
    let mut side = caps.max_texture_side.min(MAX_TARGET_SIDE);
    if quality == Quality::Reduced {
        side = side.min(REDUCED_TARGET_SIDE);
    }
    let side = side.max(1) as u16;
    let sizes: Vec<[u16; 2]> = kept
        .iter()
        .map(|t| t.1.size.map(|n| n.clamp(1, side)))
        .collect();
    for (t, &to) in kept.iter().zip(&sizes) {
        if t.1.size != to {
            let (target, from) = (t.0, t.1.size);
            b.warnings
                .push(PlanWarning::TargetClamped { target, from, to });
        }
    }
    let bytes = |s: &[u16; 2]| u64::from(s[0]) * u64::from(s[1]) * 4;
    let mut n = kept.len();
    while sizes[..n].iter().map(bytes).sum::<u64>() > TARGET_POOL_BYTES {
        n -= 1;
        b.warnings.push(PlanWarning::PoolFull(kept[n].0));
    }
    for ((id, desc, _), size) in kept[..n].iter().copied().zip(&sizes) {
        let size = size.map(u32::from);
        b.out.push(Pass::Target {
            id: *id,
            size,
            view: desc.view,
            content: desc.content,
            ambient: desc.ambient,
            clear: desc.clear,
            filter: desc.filter,
        });
        b.chain(
            Owner::Target(*id),
            &desc.post,
            MAX_OWN_PASSES,
            [0, 0, size[0], size[1]],
        );
    }
}
