// The composer's nearest copy: the source texture drawn into `place` (`x, y, w, h` in pixels of the target, which
// may reach past its edges). Each target pixel loads the source texel under its centre; a place of the source's own
// size at the origin copies texel for texel.
@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var<uniform> place: vec4<f32>;

@vertex
fn vs(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    let p = vec2(f32((vi << 1u) & 2u), f32(vi & 2u));
    return vec4(p * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let dims = textureDimensions(source);
    let at = floor((p.xy - place.xy) * vec2<f32>(dims) / place.zw);
    let texel = clamp(vec2<i32>(at), vec2(0), vec2<i32>(dims) - 1);
    return textureLoad(source, texel, 0);
}
