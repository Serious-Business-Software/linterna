// One camera's part of the small 3D picture, enlarged smoothly over its part of the scene. Reading stops half a pixel
// inside the part, so split screen views never mix.
struct Places { small: vec4<f32>, big: vec4<f32> }
@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var smooth_samp: sampler;
@group(0) @binding(2) var<uniform> places: Places;
@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u)) * 2.0 - 1.0, 0.0, 1.0);
}
@fragment
fn fs_main(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let first = places.small.xy;
    let at = first + (p.xy - places.big.xy) * places.small.zw / places.big.zw;
    let inside = clamp(at, first + 0.5, first + places.small.zw - 0.5);
    return textureSampleLevel(picture, smooth_samp, inside / vec2<f32>(textureDimensions(picture)), 0.0);
}
