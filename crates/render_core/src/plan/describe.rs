//! Stable text for resolved plans, post passes and warnings, for tests, tools and agents.

use super::{Pass, PlanWarning, Resolved, stage_name};
use crate::present::units;
use fixed::Fx;
use game::render::{Filter, LayerRange, PostPass, Scale, TargetContent};
use game::{Rgba, View};
use std::fmt;

/// Two decimal places, never `-0.00`.
fn num(v: f64) -> String {
    format!("{:.2}", (v * 100.0).round() / 100.0 + 0.0)
}

fn fx(v: &Fx) -> String {
    num(f64::from(v.0) / 65536.0)
}

fn rgba(c: &Rgba) -> String {
    format!("rgba({}, {}, {}, {})", c.r, c.g, c.b, c.a)
}

fn view(v: &View) -> String {
    let (x, y) = (num(units(v.center, 0)), num(units(v.center, 1)));
    format!("view ({x}, {y}) half {}", fx(&v.half_height))
}

fn rect<T: fmt::Display>(r: &[T; 4]) -> String {
    format!("[{} {} {} {}]", r[0], r[1], r[2], r[3])
}

fn layers(r: &LayerRange) -> String {
    match *r == LayerRange::ALL {
        true => "layers all".to_string(),
        false => format!("layers {}..={}", r.min, r.max),
    }
}

fn ambient(a: &Option<u8>) -> String {
    a.map_or("ambient game".to_string(), |a| format!("ambient {a}"))
}

/// `integer` or `fit`.
pub fn scale_name(s: Scale) -> &'static str {
    match s {
        Scale::Integer => "integer",
        Scale::Fit => "fit",
    }
}

/// A post pass and its parameters, as `pixelate cell 4`; sizes and factors have two decimals.
pub fn pass_text(p: &PostPass) -> String {
    match p {
        PostPass::Bloom {
            threshold: t,
            intensity: i,
            radius: r,
        } => format!("bloom threshold {t} intensity {} radius {r}", fx(i)),
        PostPass::Crt {
            curvature: c,
            scanlines: s,
            mask: m,
        } => format!("crt curvature {} scanlines {s} mask {m}", fx(c)),
        PostPass::Grade {
            exposure: e,
            contrast: c,
            saturation: s,
            tint: t,
        } => {
            let (e, c, s, t) = (fx(e), fx(c), fx(s), rgba(t));
            format!("grade exposure {e} contrast {c} saturation {s} tint {t}")
        }
        PostPass::Lut {
            lut,
            frame: f,
            strength: s,
        } => format!("lut {:?} frame {f} strength {s}", lut.name()),
        PostPass::Vignette {
            strength: s,
            radius: r,
            color: c,
        } => format!("vignette strength {s} radius {} color {}", fx(r), rgba(c)),
        PostPass::Pixelate { cell } => format!("pixelate cell {cell}"),
        PostPass::Chromatic { offset } => format!("chromatic offset {}", fx(offset)),
        PostPass::ColorFilter { filter, strength } => {
            format!("color filter {filter:?} strength {strength}")
        }
        PostPass::Custom { shader, .. } => format!("custom {shader:?}"),
        PostPass::Transition {
            shape,
            coverage: c,
            center: [x, y],
            color,
        } => format!(
            "transition {shape:?} coverage {} center {x} {y} color {}",
            fx(c),
            rgba(color)
        ),
    }
}

fn target_line(p: &Pass) -> String {
    let Pass::Target {
        id,
        size,
        view: v,
        content,
        ambient: a,
        clear,
        filter,
    } = p
    else {
        return String::new();
    };
    let content = match content {
        TargetContent::Layers(r) => layers(r),
        TargetContent::List => "own list".to_string(),
    };
    let filter = match filter {
        Filter::Nearest => "nearest",
        Filter::Linear => "linear",
    };
    let (v, a, c) = (view(v), ambient(a), rgba(clear));
    let size = format!("{}x{}", size[0], size[1]);
    format!(
        "target {}: {size}, {content}, {v}, {a}, clear {c}, {filter}",
        id.0
    )
}

fn pass_line(p: &Pass) -> String {
    match p {
        Pass::Target { .. } => target_line(p),
        Pass::Camera {
            id,
            rect: r,
            view: v,
            layers: l,
            ambient: a,
            clear,
        } => {
            let name = id.map_or("camera (game view)".to_string(), |c| {
                format!("camera {}", c.0)
            });
            let v = v
                .as_ref()
                .map_or(String::new(), |v| format!(", {}", view(v)));
            let c = clear.as_ref().map_or("none".to_string(), rgba);
            let (r, l, a) = (rect(r), layers(l), ambient(a));
            format!("{name}: {r}{v}, {l}, {a}, clear {c}")
        }
        Pass::Post {
            owner,
            index,
            pass,
            area,
        } => {
            let (o, t, a) = (stage_name(*owner), pass_text(pass), rect(area));
            format!("post {o} #{index}: {t} in {a}")
        }
        Pass::Screen { rect: r } => format!("screen: {}", rect(r)),
        Pass::Upscale {
            from,
            rect: r,
            scale,
        } => format!(
            "upscale {}x{} {}: {}",
            from[0],
            from[1],
            scale_name(*scale),
            rect(r)
        ),
        Pass::Output { size } => format!("output {}x{}", size[0], size[1]),
    }
}

impl Resolved {
    /// The scene size, then one line per pass in the order they run; stable text for tests and agents.
    pub fn describe(&self) -> String {
        let scene = format!("scene {}x{}", self.scene[0], self.scene[1]);
        let lines = self.passes.iter().map(pass_line);
        std::iter::once(scene)
            .chain(lines)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

impl fmt::Display for PlanWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PlanWarning::CameraDropped(c) => write!(f, "camera {} dropped: at most 4 cameras", c.0),
            PlanWarning::TargetDropped(t) => write!(f, "target {} dropped: at most 8 targets", t.0),
            PlanWarning::PassDropped { stage, index } => {
                write!(f, "{stage} pass {index} dropped: too many passes")
            }
            PlanWarning::TargetClamped { target, from, to } => {
                let (t, [fw, fh], [tw, th]) = (target.0, from, to);
                write!(f, "target {t} clamped from {fw}x{fh} to {tw}x{th}")
            }
            PlanWarning::TargetNotLower { drawn_in, target } => match drawn_in {
                Some(d) => write!(
                    f,
                    "target {} draws nothing in target {}: only lower ids can be drawn there",
                    target.0, d.0
                ),
                None => write!(f, "target {} draws nothing: its id is not lower", target.0),
            },
            PlanWarning::TargetMissing(t) => {
                write!(
                    f,
                    "target {} draws nothing: the frame does not render it",
                    t.0
                )
            }
            PlanWarning::EmptyViewport(c) => write!(f, "camera {} skipped: empty viewport", c.0),
            PlanWarning::PoolFull(t) => {
                write!(f, "target {} dropped: the target pool is full", t.0)
            }
            PlanWarning::MaterialIgnored { material, item } => {
                write!(f, "material {material:?} ignored on a {item}")
            }
            PlanWarning::MaterialDropped(m) => write!(
                f,
                "material {:?} drawn plainly: at most 32 materials in one frame",
                m.name()
            ),
        }
    }
}
