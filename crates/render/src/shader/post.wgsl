struct LnPostIn {
    uv: vec2<f32>,
    px: vec2<f32>,
};
@group(1) @binding(5) var ln_input_tex: texture_2d<f32>;
@group(1) @binding(6) var ln_input_smp: sampler;

// The input spans the whole input texture, which may differ in size from the area drawn (bloom's levels);
// `ln_frame.resolution` and `texel` describe the area drawn. Both helpers clamp to the input's edge texels.
fn ln_source(uv: vec2<f32>) -> vec4<f32> {
    let half = 0.5 / vec2<f32>(textureDimensions(ln_input_tex));
    return textureSampleLevel(ln_input_tex, ln_input_smp, clamp(uv, half, vec2<f32>(1.0) - half), 0.0);
}

fn ln_source_px(px: vec2<i32>) -> vec4<f32> {
    let last = vec2<i32>(textureDimensions(ln_input_tex)) - 1;
    return textureLoad(ln_input_tex, clamp(px, vec2<i32>(0), last), 0);
}

struct LnPostVary {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

// One triangle over the area drawn: uv runs 0..1 across it, y down.
@vertex
fn ln_post_vs(@builtin(vertex_index) vi: u32) -> LnPostVary {
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    var o: LnPostVary;
    o.pos = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    o.uv = uv;
    return o;
}

@fragment
fn ln_post_fs(v: LnPostVary) -> @location(0) vec4<f32> {
    return post(LnPostIn(v.uv, v.uv * ln_frame.resolution));
}
