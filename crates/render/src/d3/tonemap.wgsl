struct EnvUbo { skip: array<vec4<f32>, 36>, fog0: vec4<f32>, fog1: vec4<f32> }
@group(0) @binding(0) var hdr_tex: texture_2d<f32>;
@group(0) @binding(1) var<uniform> env: EnvUbo;
@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u)) * 2.0 - 1.0, 0.0, 1.0);
}
fn agx_tonemap(col: vec3<f32>) -> vec3<f32> {
    let m = mat3x3<f32>(vec3(0.84247906, 0.04232824, 0.04237565), vec3(0.07843360, 0.87846864, 0.07843360), vec3(0.07922375, 0.07916613, 0.87914297));
    let inv = mat3x3<f32>(vec3(1.19687900, -0.05289685, -0.05297163), vec3(-0.09802088, 1.15190313, -0.09804345), vec3(-0.09902974, -0.09896118, 1.15107367));
    let x = clamp((log2(max(m * max(col, vec3(0.0)), vec3(1e-10))) + 12.47393) / 16.5, vec3(0.0), vec3(1.0));
    let x2 = x * x;
    let x4 = x2 * x2;
    let s = 15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2 + 0.1191 * x - 0.00232;
    let v = pow(max(inv * s, vec3(0.0)), vec3(2.53));
    let l = dot(v, vec3(0.2126, 0.7152, 0.0722));
    return clamp(vec3(l) + 1.35 * (v - vec3(l)), vec3(0.0), vec3(1.0));
}
@fragment
fn fs_main(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let c = textureLoad(hdr_tex, vec2<i32>(p.xy), 0);
    let mode = env.fog1.z;
    let x = max(c.rgb, vec3(0.0));
    var rgb = clamp(x, vec3(0.0), vec3(1.0));
    if (mode < 0.5) { rgb = agx_tonemap(x); }
    else if (mode < 1.5) { rgb = clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3(0.0), vec3(1.0)); }
    return vec4<f32>(rgb, c.a);
}
