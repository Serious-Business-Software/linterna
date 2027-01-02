#[test]
fn duplicate_samples() {
    let s = "@group(0) @binding(0) var t:texture_2d<f32>; @group(0) @binding(1) var sm:sampler; @fragment fn main(@location(0) uv:vec2f)->@location(0) vec4f{return textureSample(t,sm,uv)+textureSample(t,sm,uv);}";
    assert!(scan(s).unwrap().iter().any(|f| f.rule == "shader-sample"));
}

use super::Finding;
use naga::{Expression as E, MathFunction as M, ShaderStage, Span, Statement as S};
use std::collections::HashSet;

fn branches(
    block: &naga::Block,
    uniform: &HashSet<naga::Handle<E>>,
    emit: &mut impl FnMut(Span, &'static str, &'static str),
) {
    for (stmt, span) in block.span_iter() {
        match stmt {
            S::Kill => emit(
                *span,
                "shader-depth",
                "Discard can limit early depth rejection. Measure overdraw before changing cutouts.",
            ),
            S::If {
                condition,
                accept,
                reject,
            } => {
                if !uniform.contains(condition) {
                    emit(
                        *span,
                        "shader-branch",
                        "Potential divergent control flow. Compare coherent inputs or specialization.",
                    );
                }
                branches(accept, uniform, emit);
                branches(reject, uniform, emit);
            }
            S::Loop {
                body, continuing, ..
            } => {
                branches(body, uniform, emit);
                branches(continuing, uniform, emit);
            }
            S::Switch { cases, .. } => {
                for c in cases {
                    branches(&c.body, uniform, emit)
                }
            }
            S::Block(b) => branches(b, uniform, emit),
            _ => {}
        }
    }
}

#[path = "shader_link.rs"]
mod shader_link;

#[cfg(test)]
pub fn scan(src: &str) -> Result<Vec<Finding>, String> {
    scan_path("", src)
}
pub fn scan_path(path: &str, src: &str) -> Result<Vec<Finding>, String> {
    let module = shader_link::parse(path, src)?;
    let mut out = vec![];
    let mut check = |name: &str, span: Span, rule: &'static str, advice: &'static str| {
        let Some(r) = span.to_range().filter(|r| r.end <= src.len()) else {
            return;
        };
        let loc = span.location(src);
        out.push(Finding {
            function: name.to_owned(),
            line: loc.line_number as usize,
            column: loc.line_position as usize,
            outer: None,
            score: if matches!(rule, "shader-sample" | "shader-inverse" | "shader-skin") {
                12
            } else {
                7
            },
            rule,
            name: src[r].chars().take(72).collect(),
            advice,
        });
    };
    for (_, g) in module.global_variables.iter() {
        if matches!(
            g.space,
            naga::AddressSpace::Uniform | naga::AddressSpace::Storage { .. }
        ) && matches!(module.types[g.ty].inner,naga::TypeInner::Struct{span,..} if span>=2048)
        {
            check(
                "bindings",
                module.types.get_span(g.ty),
                "shader-layout",
                "At least 2 KiB per structure. Check padding, unused fields and update frequency.",
            );
        }
    }
    let helpers = module
        .functions
        .iter()
        .map(|(_, f)| (f.name.as_deref().unwrap_or("helper"), f, None));
    for (name, f, stage) in helpers.chain(
        module
            .entry_points
            .iter()
            .map(|e| (e.name.as_str(), &e.function, Some(e.stage))),
    ) {
        let mut emit = |span, rule, advice| check(name, span, rule, advice);
        if stage == Some(ShaderStage::Vertex) {
            for arg in &f.arguments {
                if let naga::TypeInner::Struct { ref members, .. } = module.types[arg.ty].inner
                    && members
                        .iter()
                        .filter(|m| matches!(m.binding, Some(naga::Binding::Location { .. })))
                        .count()
                        >= 6
                {
                    emit(
                        module.types.get_span(arg.ty),
                        "shader-vertex",
                        "Six or more input locations. Measure vertex fetch bytes and split depth-only streams.",
                    );
                }
            }
        }
        let mut samples = HashSet::new();
        let mut uniform = HashSet::new();
        let mut math = HashSet::new();
        let mut indices = 0;
        for (id, e) in f.expressions.iter() {
            let span = f.expressions.get_span(id);
            let text = span.to_range().and_then(|r| src.get(r)).unwrap_or("");
            let constant = match *e {
                E::GlobalVariable(g) => {
                    module.global_variables[g].space == naga::AddressSpace::Uniform
                }
                E::Literal(_) | E::Constant(_) | E::ZeroValue(_) => true,
                E::Load { pointer: p }
                | E::AccessIndex { base: p, .. }
                | E::Swizzle { vector: p, .. }
                | E::Unary { expr: p, .. } => uniform.contains(&p),
                E::Binary { left, right, .. } => {
                    uniform.contains(&left) && uniform.contains(&right)
                }
                E::Access { index, base } => {
                    if !uniform.contains(&index) {
                        indices += 1;
                        if indices == 4 {
                            emit(
                                span,
                                "shader-index",
                                "Repeated varying indices. Profile gather traffic and locality.",
                            );
                        }
                    }
                    uniform.contains(&index) && uniform.contains(&base)
                }
                E::ImageSample { .. } => {
                    if !text.is_empty() && !samples.insert(text) {
                        emit(
                            span,
                            "shader-sample",
                            "Repeated sample expression. Verify control flow and derivatives before reusing.",
                        );
                    }
                    false
                }
                E::Math {
                    fun,
                    arg,
                    arg1,
                    arg2,
                    arg3,
                } => {
                    let shared = Some(arg)
                        .into_iter()
                        .chain(arg1)
                        .chain(arg2)
                        .chain(arg3)
                        .all(|a| uniform.contains(&a));
                    if matches!(fun, M::Inverse | M::Determinant) {
                        emit(
                            span,
                            "shader-inverse",
                            "Check for a per-invocation matrix inverse or determinant.",
                        );
                    }
                    if matches!(
                        fun,
                        M::Normalize
                            | M::Pow
                            | M::Sin
                            | M::Cos
                            | M::Exp
                            | M::Log
                            | M::Acos
                            | M::Atan2
                            | M::Sqrt
                            | M::InverseSqrt
                    ) {
                        if shared {
                            emit(
                                span,
                                "shader-uniform",
                                "Uniform-only math can be computed once per change.",
                            );
                        }
                        if !math.insert(fun) {
                            emit(
                                span,
                                "shader-math",
                                "Repeated expensive math. Check common inputs and precision.",
                            );
                        }
                        if !shared && stage == Some(ShaderStage::Fragment) {
                            emit(
                                span,
                                "shader-fragment",
                                "Test moving work to vertices only if interpolation preserves appearance.",
                            );
                        }
                    }
                    shared
                }
                _ => false,
            };
            if constant {
                uniform.insert(id);
            }
            if text.contains("bones[") && text.contains("* w.w") && samples.insert("skin-lanes") {
                emit(
                    span,
                    "shader-skin",
                    "All four joint lanes evaluated. Measure zero weights before specializing by influence count.",
                );
            }
        }
        branches(&f.body, &uniform, &mut emit);
    }
    Ok(out)
}

#[test]
fn engine_templates_resolve_with_local_spans() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates");
    let mut tested = 0;
    for dir in [
        "render/src",
        "render/src/d3",
        "render/src/shader",
        "render/src/shaders",
        "render/src/post",
        "samples/shaders",
    ] {
        for file in std::fs::read_dir(root.join(dir)).unwrap() {
            let path = file.unwrap().path();
            if path.extension().is_none_or(|e| e != "wgsl") {
                continue;
            }
            let src = std::fs::read_to_string(&path).unwrap();
            let name = path.to_str().unwrap();
            let hits = scan_path(name, &src).unwrap_or_else(|err| panic!("{name}: {err}"));
            for hit in hits {
                assert!(
                    src.lines().nth(hit.line - 1).is_some(),
                    "{name}:{}",
                    hit.line
                );
                assert!(src.contains(&hit.name));
            }
            tested += 1;
        }
    }
    assert!(tested >= 52);
}

#[test]
fn fragment_findings_exclude_dependencies() {
    let source = "// material test\nfn material(i: LnMaterialIn) -> vec4f {\n if i.uv.x < 0.1 { discard; }\n return ln_sprite(i);\n}";
    let hits = scan(source).unwrap();
    assert!(hits.iter().any(|h| h.rule == "shader-depth" && h.line == 3));
    assert!(hits.iter().all(|h| h.function == "material"));
    assert!(scan("fn material(i: LnMaterialIn)->vec4f {return no_such_function(i);}").is_err());
}
