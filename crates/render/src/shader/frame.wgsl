// ---- linterna prelude ----
// Composed after a game's shader file, so its diagnostics keep the game file's line numbers.
struct LnFrame {
    time: f32,
    alpha: f32,
    tick: u32,
    tick_rate: u32,
    resolution: vec2<f32>,
    texel: vec2<f32>,
    virtual_px: f32,
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
};
@group(0) @binding(0) var<uniform> ln_frame: LnFrame;
@group(1) @binding(0) var<uniform> ln_params: array<vec4<f32>, 4>;
@group(1) @binding(1) var ln_extra0_tex: texture_2d<f32>;
@group(1) @binding(2) var ln_extra0_smp: sampler;
@group(1) @binding(3) var ln_extra1_tex: texture_2d<f32>;
@group(1) @binding(4) var ln_extra1_smp: sampler;

fn ln_param(n: u32) -> vec4<f32> {
    return ln_params[n & 3u];
}

fn ln_extra0(uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(ln_extra0_tex, ln_extra0_smp, uv, 0.0);
}

fn ln_extra1(uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(ln_extra1_tex, ln_extra1_smp, uv, 0.0);
}
