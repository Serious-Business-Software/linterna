// The lights near a place, from the lists that `light_cells.rs` makes.
struct Light { point_pos: vec4<f32>, point_color: vec4<f32>, spot_dir: vec4<f32>, spot_extra: vec4<f32> }
// One light of a list, 128 when there are no more, and what is left of the list.
struct Found { at: u32, base: u32, left: vec4<u32> }
fn light_at(i: u32) -> Light {
    let first = 16u + 4u * i;
    return Light(
        bitcast<vec4<f32>>(cells_at(first)),
        bitcast<vec4<f32>>(cells_at(first + 1u)),
        bitcast<vec4<f32>>(cells_at(first + 2u)),
        bitcast<vec4<f32>>(cells_at(first + 3u)),
    );
}
fn next_light(last: Found) -> Found {
    var found = last;
    for (var word = 0u; word < 4u; word = word + 1u) {
        if (found.left.x != 0u) { break; }
        found.left = vec4<u32>(found.left.yzw, 0u);
        found.base = found.base + 32u;
    }
    if (found.left.x == 0u) {
        found.at = 128u;
        return found;
    }
    // The lowest bit alone is a power of two, whose place is the exponent of the same number as a float.
    let low = found.left.x & (~found.left.x + 1u);
    found.left.x = found.left.x ^ low;
    found.at = found.base + (bitcast<u32>(f32(low)) >> 23u) - 127u;
    return found;
}
fn first_light(at: vec3<f32>) -> Found {
    let head = bitcast<vec4<f32>>(cells_at(0u));
    let perspective = head.w > 0.5;
    let depth = -dot(cam.cam_rot[2].xyz, at);
    // Nothing behind the eye is in a cell, such as the middle of a particle that is just in front.
    if (perspective && depth <= 0.0) { return next_light(Found(0u, 0u, vec4<u32>(0xffffffffu))); }
    let clip = cam.view_proj * vec4<f32>(at, 1.0);
    let across = clamp((clip.xy / clip.w * 0.5 + 0.5) * vec2<f32>(16.0, 9.0), vec2<f32>(0.0), vec2<f32>(15.0, 8.0));
    let along = select(depth, log2(max(depth, 1e-9)), perspective);
    let slice = clamp((along - head.x) * head.y, 0.0, 23.0);
    let cell = u32(across.x) + 16u * (u32(across.y) + 9u * u32(slice));
    return next_light(Found(0u, 0u, cells_at(528u + cell)));
}
