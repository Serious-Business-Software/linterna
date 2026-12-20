//! The portable profile's last two checks (Fixed rule 12): the deny list of built-ins that GLSL ES 3.00 lacks
//! (scanned first, so each error has its position), then the translation to GLSL ES 3.00 that WebGL2 runs.

use super::front::place;
use super::{ShaderError, ShaderErrorKind};
use naga::back::glsl;
use naga::valid::ModuleInfo;
use naga::{Expression, ImageQuery, MathFunction as M, Module, Span};

/// The WGSL name of a denied built-in.
fn denied(e: &Expression) -> Option<&'static str> {
    Some(match e {
        Expression::Math { fun, .. } => match fun {
            M::CountOneBits => "countOneBits",
            M::CountLeadingZeros => "countLeadingZeros",
            M::CountTrailingZeros => "countTrailingZeros",
            M::ReverseBits => "reverseBits",
            M::ExtractBits => "extractBits",
            M::InsertBits => "insertBits",
            M::FirstLeadingBit => "firstLeadingBit",
            M::FirstTrailingBit => "firstTrailingBit",
            M::Pack4x8snorm => "pack4x8snorm",
            M::Pack4x8unorm => "pack4x8unorm",
            M::Unpack4x8snorm => "unpack4x8snorm",
            M::Unpack4x8unorm => "unpack4x8unorm",
            M::Dot4U8Packed => "dot4U8Packed",
            M::Dot4I8Packed => "dot4I8Packed",
            _ => return None,
        },
        Expression::ImageSample {
            gather: Some(_),
            depth_ref: Some(_),
            ..
        } => "textureGatherCompare",
        Expression::ImageSample {
            gather: Some(_), ..
        } => "textureGather",
        Expression::ImageQuery {
            query: ImageQuery::NumLevels,
            ..
        } => "textureNumLevels",
        Expression::ImageQuery {
            query: ImageQuery::NumLayers,
            ..
        } => "textureNumLayers",
        Expression::ImageQuery {
            query: ImageQuery::NumSamples,
            ..
        } => "textureNumSamples",
        Expression::AtomicResult { .. } => "atomic built-ins",
        Expression::SubgroupBallotResult | Expression::SubgroupOperationResult { .. } => {
            "subgroup built-ins"
        }
        _ => return None,
    })
}

/// Refuses the denied built-in that comes first in the composed module, in any function, called or not.
pub(crate) fn deny_list(
    name: &str,
    game_len: usize,
    composed: &str,
    module: &Module,
) -> Result<(), ShaderError> {
    let functions = module.functions.iter().map(|(_, f)| f);
    let functions = functions.chain(module.entry_points.iter().map(|e| &e.function));
    let hits = functions.flat_map(|f| {
        let span = |h| f.expressions.get_span(h);
        f.expressions
            .iter()
            .filter_map(move |(h, e)| Some((span(h), denied(e)?)))
    });
    let start = |s: &Span| s.to_range().map_or(usize::MAX, |r| r.start);
    match hits.min_by_key(|(span, _)| start(span)) {
        None => Ok(()),
        Some((span, word)) => {
            let at = place(composed, game_len, span);
            let message = format!("`{word}` is not available in WebGL2 (GLSL ES 3.00)");
            Err(ShaderError::new(
                name,
                ShaderErrorKind::Portability,
                at,
                message,
            ))
        }
    }
}

/// Writes every entry point as GLSL ES 3.00 for WebGL, as wgpu's GL backend does.
pub(crate) fn translate(name: &str, module: &Module, info: &ModuleInfo) -> Result<(), ShaderError> {
    let version = glsl::Version::Embedded {
        version: 300,
        is_webgl: true,
    };
    let options = glsl::Options {
        version,
        ..glsl::Options::default()
    };
    for ep in &module.entry_points {
        let pipeline = glsl::PipelineOptions {
            shader_stage: ep.stage,
            entry_point: ep.name.clone(),
            multiview: None,
        };
        let mut out = String::new();
        glsl::Writer::new(
            &mut out,
            module,
            info,
            &options,
            &pipeline,
            Default::default(),
        )
        .and_then(|mut w| w.write())
        .map_err(|e| {
            let message = format!("cannot be translated to GLSL ES 3.00 for WebGL2: {e}");
            ShaderError::new(name, ShaderErrorKind::Portability, None, message)
        })?;
    }
    Ok(())
}

/// Everything that keeps an engine shader module `source` from WebGL2 (CL contract rule 16), one message each: a
/// parse or validation error, every denied built-in, an entry point GLSL ES 3.00 cannot express, and a vertex stage
/// passing more than 8 inter-stage locations. Empty when the module is portable.
pub fn portable_violations(source: &str) -> Vec<String> {
    let (module, info) = match super::front::parse_and_validate("engine", 0, source) {
        Ok(parsed) => parsed,
        Err(e) => return vec![e.to_string()],
    };
    let functions = module.functions.iter().map(|(_, f)| f);
    let functions = functions.chain(module.entry_points.iter().map(|e| &e.function));
    let mut out: Vec<String> = functions
        .flat_map(|f| f.expressions.iter().filter_map(|(_, e)| denied(e)))
        .map(|word| format!("`{word}` is not available in WebGL2 (GLSL ES 3.00)"))
        .collect();
    out.dedup();
    if let Err(e) = translate("engine", &module, &info) {
        out.push(e.message);
    }
    for ep in module
        .entry_points
        .iter()
        .filter(|e| e.stage == naga::ShaderStage::Vertex)
    {
        let locations =
            ep.function
                .result
                .as_ref()
                .map_or(0, |r| match &module.types[r.ty].inner {
                    naga::TypeInner::Struct { members, .. } => members
                        .iter()
                        .filter(|m| matches!(m.binding, Some(naga::Binding::Location { .. })))
                        .count(),
                    _ => usize::from(matches!(r.binding, Some(naga::Binding::Location { .. }))),
                });
        if locations > 8 {
            out.push(format!(
                "`{}` passes {locations} inter-stage locations, more than 8",
                ep.name
            ));
        }
    }
    out
}
