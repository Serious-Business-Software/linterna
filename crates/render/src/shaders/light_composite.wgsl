// Multiplies the world drawn so far by the light buffer, capped at full daylight. The pipeline's blend does the
// multiply (source times destination), so this only reads the buffer texel under each pixel.
@group(0) @binding(0) var light: texture_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    let p = vec2(f32((vi << 1u) & 2u), f32(vi & 2u));
    return vec4(p * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let l = textureLoad(light, vec2<i32>(p.xy), 0);
    return vec4(min(l.rgb, vec3(1.0)), 1.0);
}
