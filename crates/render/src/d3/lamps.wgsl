// Shadows from point and spot lights. Each that casts them has maps in one texture, and places in them are relative to
// the light.
struct LampFace {
    vp: mat4x4<f32>,
    // Where the map is in the texture, which is always two lights with three faces each wide: left, top, width, height.
    rect: vec4<f32>,
    // How large a texel is at distance 1.
    texel: vec4<f32>,
}
struct LampFaces { all: array<LampFace, 48> }
@group(0) @binding(4) var lamp_tex: texture_depth_2d;
@group(0) @binding(5) var lamp_samp: sampler_comparison;
@group(0) @binding(6) var<uniform> lamp_faces: LampFaces;
// Which of six maps holds the way to a place: +x, -x, +y, -y, +z, -z.
fn lamp_side(place: vec3<f32>) -> u32 {
    let size = abs(place);
    if (size.x >= size.y && size.x >= size.z) { return select(1u, 0u, place.x > 0.0); }
    if (size.y >= size.z) { return select(3u, 2u, place.y > 0.0); }
    return select(5u, 4u, place.z > 0.0);
}
// How much of a light comes to `at` past what is between. A surface that faces `n` is looked up a little beside its
// place, and `toward` nearer to the light, or it would darken itself.
fn lamp_reaches(light: Light, at: vec3<f32>, n: vec3<f32>, toward: f32) -> f32 {
    let apart = at - light.point_pos.xyz;
    let far = length(apart);
    let way = apart / max(far, 1e-4);
    if (far >= light.point_pos.w) { return 1.0; }
    if (light.spot_extra.y > 0.5 && dot(way, light.spot_dir.xyz) < light.spot_extra.x - 1e-3) { return 1.0; }
    let first = u32(light.spot_extra.z) - 1u;
    let texel = lamp_faces.all[first].texel.x;
    let beside = 1.5 * texel * far * (1.25 - max(-dot(n, way), 0.0));
    // Half a texel nearer as well, for a floor just where it meets a wall: `n` does not lead away from that.
    let place = (apart + n * beside) * (1.0 - min(toward / max(far, 1e-4) + 0.5 * texel, 0.9));
    let single = lamp_faces.all[first].rect.z > 0.25;
    let face = lamp_faces.all[first + select(lamp_side(place), 0u, single)];
    let there = face.vp * vec4<f32>(place, 1.0);
    let w = max(there.w, 1e-6);
    let uv = face.rect.xy + (vec2<f32>(there.x, -there.y) / w * 0.5 + 0.5) * face.rect.zw;
    let depth = min(there.z / w, 1.0);
    let half_texel = 0.5 / vec2<f32>(textureDimensions(lamp_tex));
    let low = face.rect.xy + half_texel;
    let high = face.rect.xy + face.rect.zw - half_texel;
    var sum = 0.0;
    for (var k = 0u; k < 4u; k = k + 1u) {
        let corner = vec2<f32>(f32(k & 1u), f32(k >> 1u)) * 2.0 - 1.0;
        sum = sum + textureSampleCompareLevel(lamp_tex, lamp_samp, clamp(uv + corner * half_texel, low, high), depth);
    }
    return sum * 0.25;
}
fn lamp_lit(light: Light, at: vec3<f32>, n: vec3<f32>, toward: f32) -> Light {
    var lit = light;
    if (light.spot_extra.z > 0.5) {
        lit.point_color.w = light.point_color.w * mix(1.0, lamp_reaches(light, at, n, toward), light.spot_extra.w);
    }
    return lit;
}
