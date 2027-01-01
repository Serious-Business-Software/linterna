// The share of a lamp that reaches a place through what is in front of it. All places on the way to the lamp are at one
// place in its map, and only their depth differs.
fn lamp_inside(light: Light, at: vec3<f32>, l: vec3<f32>, vis: f32) -> vec3<f32> {
    if (light.spot_extra.z < 0.5 || !wants_way_in(vis, l)) { return vec3<f32>(0.0); }
    let far = max(length(at - light.point_pos.xyz), 1e-4);
    let first = u32(light.spot_extra.z) - 1u;
    let texel = lamp_faces.all[first].texel.x * far;
    let fine = fine_enough(texel);
    if (fine <= 0.0 || far >= light.point_pos.w) { return vec3<f32>(0.0); }
    let apart = off_the_edge(at, l, texel) - light.point_pos.xyz;
    let single = lamp_faces.all[first].rect.z > 0.25;
    let face = lamp_faces.all[first + select(lamp_side(apart), 0u, single)];
    let origin = face.vp * vec4<f32>(0.0, 0.0, 0.0, 1.0);
    let whole = face.vp * vec4<f32>(apart, 0.0);
    let there = origin + whole;
    let uv = face.rect.xy + (vec2<f32>(there.x, -there.y) / max(there.w, 1e-6) * 0.5 + 0.5) * face.rect.zw;
    let pixel = 1.0 / vec2<f32>(textureDimensions(lamp_tex));
    let low = face.rect.xy + 0.5 * pixel;
    let high = face.rect.xy + face.rect.zw - 0.5 * pixel;
    var sum = vec3<f32>(0.0);
    for (var i = 0.0; i < draw.inside_tint.w; i = i + 1.0) {
        let way = way_in(i, draw.inside_tint.w);
        let place = origin + whole * (1.0 - min((way.in + texel) / far, 0.9));
        let depth = min(place.z / max(place.w, 1e-6), 1.0);
        sum = sum + way.share * textureSampleCompareLevel(lamp_tex, lamp_samp, clamp(uv + way.aside * pixel, low, high), depth);
    }
    return sum * fine * light.spot_extra.w;
}
fn lamp_seen(light: Light, at: vec3<f32>, n: vec3<f32>) -> f32 {
    if (light.spot_extra.z < 0.5) { return 1.0; }
    return mix(1.0, lamp_reaches(light, at, n, 0.0), light.spot_extra.w);
}
