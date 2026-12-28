// What the survey of a camera's view holds for each of its pixels, and how it is packed into whole numbers, which every
// device can draw to. Places and directions are the camera's: x to the right, y up, z towards the eye.
@group(0) @binding(2) var cells_tex: texture_2d<u32>;
@group(0) @binding(3) var near_tex: texture_2d<u32>;
struct Near {
    depth: f32,
    n: vec3<f32>,
    // In a survey the light that leaves the surface; after the search the light that arrives from near surfaces.
    light: vec3<f32>,
    // The share of the sky's light that near surfaces let through.
    open: f32,
}
fn cells_at(i: u32) -> vec4<u32> {
    return textureLoad(cells_tex, vec2<i32>(i32(i & 255u), i32(i >> 8u)), 0);
}
// 1: the survey's size in pixels, 1 when there is one, and the reach. 2: contact, bounce, how many lines to look along and
// how many places on each side of them. 3: half the width and height of the view, one unit ahead for a perspective camera,
// then 1 for perspective.
fn near_setting(i: u32) -> vec4<f32> { return bitcast<vec4<f32>>(cells_at(i)); }
// Two shares from 0 to 1 in one whole number. Not `pack2x16unorm`: Metal's compiler gets the packing functions wrong when
// the result goes straight to a target of whole numbers, and writes 0 or another channel's value.
fn pack_two(v: vec2<f32>) -> u32 {
    let whole = vec2<u32>(clamp(v, vec2<f32>(0.0), vec2<f32>(1.0)) * 65535.0 + 0.5);
    return whole.x | (whole.y << 16u);
}
fn unpack_two(v: u32) -> vec2<f32> {
    return vec2<f32>(f32(v & 65535u), f32(v >> 16u)) / 65535.0;
}
fn pack_near(it: Near) -> vec4<u32> {
    let flat_n = it.n.xy / max(abs(it.n.x) + abs(it.n.y) + abs(it.n.z), 1e-6);
    let folded = (1.0 - abs(flat_n.yx)) * select(vec2<f32>(-1.0), vec2<f32>(1.0), flat_n >= vec2<f32>(0.0));
    // Light on a scale of doublings, fine enough at both ends: half floats would need an extension on WebGL2.
    let light = log2(clamp(it.light, vec3<f32>(0.0), vec3<f32>(60000.0)) + 1.0) / 16.0;
    return vec4<u32>(
        bitcast<u32>(it.depth),
        pack_two(select(folded, flat_n, it.n.z >= 0.0) * 0.5 + 0.5),
        pack_two(light.xy),
        pack_two(vec2<f32>(light.z, it.open)),
    );
}
fn unpack_near(t: vec4<u32>) -> Near {
    let e = unpack_two(t.y) * 2.0 - 1.0;
    let z = 1.0 - abs(e.x) - abs(e.y);
    let folded = (1.0 - abs(e.yx)) * select(vec2<f32>(-1.0), vec2<f32>(1.0), e >= vec2<f32>(0.0));
    let last = unpack_two(t.w);
    let n = normalize(vec3<f32>(select(folded, e, z >= 0.0), z));
    let light = exp2(vec3<f32>(unpack_two(t.z), last.x) * 16.0) - 1.0;
    return Near(bitcast<f32>(t.x), n, light, last.y);
}
// The place of a surface seen in pixel `at` of the survey.
fn place_near(at: vec2<f32>, depth: f32, size: vec2<f32>, lens: vec4<f32>) -> vec3<f32> {
    let ndc = vec2<f32>(at.x / size.x * 2.0 - 1.0, 1.0 - at.y / size.y * 2.0);
    return vec3<f32>(ndc * lens.xy * select(1.0, depth, lens.z > 0.5), -depth);
}
fn load_near(at: vec2<f32>, size: vec2<f32>) -> Near {
    return unpack_near(textureLoad(near_tex, vec2<i32>(clamp(at, vec2<f32>(0.0), size - 1.0)), 0));
}
