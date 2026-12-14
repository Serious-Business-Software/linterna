// Shadow mask pass: draws shadow volume triangles into an R8Unorm mask blended with Max.
// Core umbra vertices pass uv = (1, 0) -> 1.0; penumbra wedge vertices interpolate from 1.0 to 0.0.
struct Uniforms {
    scale: vec2<f32>,
    min_half: vec2<f32>,
    palette: array<vec4<f32>, 16>,
};
@group(0) @binding(0) var<uniform> u: Uniforms;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs(@location(0) pos: vec2<f32>, @location(1) uv: vec2<f32>) -> VOut {
    var o: VOut;
    o.pos = vec4(pos * u.scale, 0.0, 1.0);
    o.uv = uv;
    return o;
}

@fragment
fn fs(i: VOut) -> @location(0) vec4<f32> {
    let t = i.uv.x / max(i.uv.x + i.uv.y, 1e-6);
    let s = t * t * (3.0 - 2.0 * t);
    return vec4(s, 0.0, 0.0, 1.0);
}
