//! Conformance test 12 of the render contract: 16-bit floats, storage buffers, atomics, subgroups and every
//! built-in on the deny list are refused as `portability` at their own line and column, while loops, constant
//! arrays, structs, derivatives, math built-ins and every public helper are accepted and translate to GLSL ES 3.00,
//! MSL 2.1 and SPIR-V 1.0.

use game::render::ShaderKind;
use naga::back::{glsl, msl, spv};
use naga::valid::{Capabilities, ValidationFlags, Validator};
use render::shader::{CheckedShader, ShaderErrorKind, check};

const MATERIAL: &str = "fn material(i: LnMaterialIn) -> vec4<f32> {\n    return ln_sprite(i);\n}\n";

fn refused(src: &str) -> (Option<u32>, Option<u32>) {
    let err = check(ShaderKind::Material, "t", src).expect_err(src);
    assert_eq!(err.kind, ShaderErrorKind::Portability, "{src}: {err}");
    assert!(err.message.contains("WebGL2"), "{err}");
    (err.line, err.column)
}

/// The composed module written as GLSL ES 3.00 (every entry point), MSL 2.1 and SPIR-V 1.0.
fn translate_all(c: &CheckedShader) {
    let module = naga::front::wgsl::parse_str(&c.composed).unwrap();
    let info = Validator::new(ValidationFlags::all(), Capabilities::empty())
        .validate(&module)
        .unwrap();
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
        let written = glsl::Writer::new(
            &mut out,
            &module,
            &info,
            &options,
            &pipeline,
            Default::default(),
        )
        .and_then(|mut w| w.write());
        written.unwrap_or_else(|e| panic!("{}: GLSL ES {}: {e}", c.name, ep.name));
        assert!(out.starts_with("#version 300 es"), "{out}");
    }
    let options = msl::Options {
        lang_version: (2, 1),
        ..msl::Options::default()
    };
    msl::write_string(&module, &info, &options, &msl::PipelineOptions::default())
        .unwrap_or_else(|e| panic!("{}: MSL: {e}", c.name));
    let options = spv::Options {
        lang_version: (1, 0),
        ..spv::Options::default()
    };
    spv::write_vec(&module, &info, &options, None)
        .unwrap_or_else(|e| panic!("{}: SPIR-V: {e}", c.name));
}

#[test]
fn half_floats_and_storage_buffers_are_refused_where_they_are_written() {
    let typed = "fn material(i: LnMaterialIn) -> vec4<f32> {\n    let h: f16 = f16(i.uv.x);\n    return vec4<f32>(f32(h));\n}\n";
    assert_eq!(refused(typed), (Some(2), Some(12)));
    let literal = "fn material(i: LnMaterialIn) -> vec4<f32> {\n    let h = 1.5h;\n    return ln_sprite(i);\n}\n";
    assert_eq!(refused(literal), (Some(2), Some(13)));
    let vector = "fn material(i: LnMaterialIn) -> vec4<f32> {\n    let v = vec4h(0.0);\n    return ln_sprite(i);\n}\n";
    assert_eq!(refused(vector), (Some(2), Some(13)));
    let storage = format!("var<storage, read> b: array<vec4<f32>>;\n{MATERIAL}");
    assert_eq!(refused(&storage), (Some(1), Some(1)));
    // Words that only look like them are fine.
    let lookalike = "fn material(i: LnMaterialIn) -> vec4<f32> {\n    let math = 1.5;\n    let quadArea = 0x1f;\n    \
                     return ln_sprite(i) * math * f32(quadArea);\n}\n";
    check(ShaderKind::Material, "t", lookalike).unwrap();
}

#[test]
fn every_deny_list_built_in_is_refused_at_its_call() {
    let numeric = [
        "countOneBits(u)",
        "countLeadingZeros(u)",
        "countTrailingZeros(u)",
        "reverseBits(u)",
        "extractBits(u, 1u, 2u)",
        "insertBits(u, u, 1u, 2u)",
        "firstLeadingBit(u)",
        "firstTrailingBit(u)",
        "pack4x8snorm(i.tint)",
        "pack4x8unorm(i.tint)",
        "unpack4x8snorm(u).x",
        "unpack4x8unorm(u).x",
        "dot4U8Packed(u, u)",
        "dot4I8Packed(u, u)",
    ];
    for call in numeric {
        let src = format!(
            "fn material(i: LnMaterialIn) -> vec4<f32> {{\n    let u = u32(i.uv.x * 9.0);\n    return vec4<f32>(f32({call}));\n}}\n"
        );
        assert_eq!(refused(&src), (Some(3), Some(26)), "{call}");
    }
    // Games cannot name a texture, but an uncalled helper can still take one and use a denied query.
    let texture = [
        "t: texture_2d<f32>, s: sampler, uv: vec2<f32>) -> vec4<f32> {\n    return textureGather(0, t, s, uv);",
        "t: texture_depth_2d, s: sampler_comparison, uv: vec2<f32>) -> vec4<f32> {\n    return textureGatherCompare(t, s, uv, 0.5);",
        "t: texture_2d<f32>) -> u32 {\n    return textureNumLevels(t);",
        "t: texture_2d_array<f32>) -> u32 {\n    return textureNumLayers(t);",
        "t: texture_multisampled_2d<f32>) -> u32 {\n    return textureNumSamples(t);",
    ];
    for body in texture {
        let src = format!("fn helper({body}\n}}\n{MATERIAL}");
        assert_eq!(refused(&src), (Some(2), Some(12)), "{body}");
    }
    let atomic_type = format!(
        "fn helper(p: ptr<function, atomic<u32>>) -> u32 {{\n    return atomicAdd(p, 1u);\n}}\n{MATERIAL}"
    );
    assert_eq!(refused(&atomic_type), (Some(1), Some(28)));
    let atomic_call = format!(
        "fn helper(p: ptr<function, u32>) -> u32 {{\n    return atomicLoad(p);\n}}\n{MATERIAL}"
    );
    assert_eq!(refused(&atomic_call), (Some(2), Some(12)));
    for call in [
        "subgroupAdd(i.uv.x)",
        "quadSwapX(i.uv.x)",
        "quadBroadcast(i.uv.x, 0u)",
    ] {
        let src = format!(
            "fn material(i: LnMaterialIn) -> vec4<f32> {{\n    return vec4<f32>({call});\n}}\n"
        );
        assert_eq!(refused(&src), (Some(2), Some(22)), "{call}");
    }
}

#[test]
fn ordinary_shading_code_is_accepted_and_translates_everywhere() {
    let material = "const WEIGHTS = array<f32, 4>(0.1, 0.2, 0.3, 0.4);\n\
        struct Wave { phase: f32, height: f32 }\n\
        fn wave(w: Wave, x: f32) -> f32 {\n    return sin(x + w.phase) * w.height;\n}\n\
        fn material(i: LnMaterialIn) -> vec4<f32> {\n\
            let f: LnFrame = ln_frame;\n\
            var sum = 0.0;\n\
            for (var k = 0u; k < 4u; k++) {\n        sum += WEIGHTS[k] * wave(Wave(f.time, 0.5), i.uv.x * f32(k));\n    }\n\
            var n = 0;\n\
            loop {\n        n += 1;\n        if n >= 3 { break; }\n    }\n\
            while sum > 10.0 {\n        sum -= 1.0;\n    }\n\
            switch n {\n        case 3: { sum += 1.0; }\n        default: { sum -= 1.0; }\n    }\n\
            let bits = ((u32(n) << 2u) ^ (u32(n) & 1u)) | 4u;\n\
            let edge = fwidth(i.uv.x) + dpdx(i.uv.y) + dpdy(i.uv.x);\n\
            let m = mix(cos(sum), tan(edge), 0.5) + pow(abs(sum), 1.5) + exp(0.1) + exp2(1.0) + log(2.0) + log2(4.0);\n\
            let r = sqrt(4.0) + inverseSqrt(4.0) + sign(sum) + floor(sum) + ceil(sum) + round(sum) + fract(sum) + trunc(sum);\n\
            let g = clamp(sum, 0.0, 1.0) + min(sum, 1.0) + max(sum, 0.0) + step(0.5, sum) + smoothstep(0.0, 1.0, sum) + saturate(sum);\n\
            let v = normalize(vec3<f32>(i.uv, 1.0)) + cross(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0));\n\
            let d = length(i.uv) + distance(i.uv, i.source_uv) + dot(v, v) + atan2(i.uv.y, i.uv.x) + reflect(v, v).x;\n\
            if i.tint.a < 0.01 {\n        discard;\n    }\n\
            let c = ln_sprite(i) + ln_sprite_at(i, i.uv) + ln_param(f.tick) + ln_extra0(i.uv) + ln_extra1(i.frag_px * f.texel);\n\
            return select(c * (m + r + g + d), i.custom, bits == 0u) * i.tint * f.virtual_px;\n\
        }\n";
    translate_all(&check(ShaderKind::Material, "everything", material).unwrap());
    let post = "fn post(i: LnPostIn) -> vec4<f32> {\n\
            var c = vec4<f32>(0.0);\n\
            for (var dy = -1; dy <= 1; dy++) {\n        for (var dx = -1; dx <= 1; dx++) {\n            \
            c += ln_source(i.uv + vec2<f32>(f32(dx), f32(dy)) * ln_frame.texel) / 9.0;\n        }\n    }\n\
            let p = ln_source_px(vec2<i32>(floor(i.px))) + ln_param(1u) + ln_extra0(i.uv) + ln_extra1(i.uv);\n\
            return mix(c, p, 0.25 + 0.25 * sin(ln_frame.time + ln_frame.alpha) + f32(ln_frame.tick_rate) * ln_frame.resolution.x);\n\
        }\n";
    translate_all(&check(ShaderKind::Post, "blur", post).unwrap());
}
