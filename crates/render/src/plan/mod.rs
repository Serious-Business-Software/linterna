//! Resolves a game's `RenderPlan` on the CPU into an ordered list of GPU passes with whole-pixel rectangles, with
//! warnings for anything dropped, clamped or not drawable (render contract, Fixed rules 5 to 9 and 13).

use crate::draw_list::camera_for_view;
use crate::frame::letterbox;
use crate::present::Camera;
use game::Rgba;
use game::View;
use game::render::{
    CameraId, HudResolution, LayerRange, PostPass, PostStage, Quality, RenderPlan, Resolution,
    Scale, TargetId,
};

pub const MAX_CAMERAS: usize = 4;
/// Post passes in each main stage.
pub const MAX_STAGE_PASSES: usize = 8;
/// Post passes per camera and per target.
pub const MAX_OWN_PASSES: usize = 4;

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
}

/// Whose post passes a `Pass::Post` belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    Camera(CameraId),
    World,
    Final,
}

/// One GPU pass. Rectangles are `[x, y, w, h]` in whole pixels of the texture the pass draws into.
#[derive(Clone, Debug, PartialEq)]
pub enum Pass {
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
    /// camera) at the aspect of its own rectangle.
    pub fn projection(&self, game_view: &View) -> Option<Camera> {
        let aspect = |w: u32, h: u32| w as f32 / h as f32;
        match self {
            Pass::Camera { rect, view, .. } => Some(camera_for_view(
                view.as_ref().unwrap_or(game_view),
                aspect(rect[2], rect[3]),
            )),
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
}

/// The passes and warnings being built.
#[derive(Default)]
struct Build {
    out: Vec<Pass>,
    warnings: Vec<PlanWarning>,
}

impl Build {
    /// Keeps the first `max` passes of `owner`'s chain over `area` and warns for the rest.
    fn chain(&mut self, owner: Owner, passes: &[PostPass], max: usize, area: [u32; 4]) {
        for (index, pass) in passes.iter().enumerate() {
            if index < max {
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
        Owner::Camera(c) => format!("camera {}", c.0),
        Owner::World => "world".to_string(),
        Owner::Final => "final".to_string(),
    }
}

/// Resolves `plan` for an output of `out_size` pixels (Fixed rules 5 to 9 and 13). Cameras come in ascending id,
/// then the World stage, screen items, the Final stage and, for a fixed resolution, the upscale; the output copy is
/// last. With `HudResolution::Native` the upscale comes before screen items, and screen items and the Final stage
/// then draw at the output's size, so the Final stage still runs after the HUD (Fixed rule 11).
pub fn resolve(
    plan: &RenderPlan,
    out_size: [u32; 2],
    _caps: &DeviceCaps,
    _quality: Quality,
) -> (Resolved, Vec<PlanWarning>) {
    let mut b = Build::default();
    let fixed = match plan.resolution_mode() {
        Resolution::Native => None,
        Resolution::Fixed { size, scale, hud } => {
            Some((size.map(|n| u32::from(n).max(1)), scale, hud))
        }
    };
    let scene = fixed.map_or(out_size, |f| f.0);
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
        rect: letterbox(hud),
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
