// The light that arrives from near surfaces, and the share of the sky's light that they let through.
var<private> near: vec4<f32> = vec4<f32>(0.0, 0.0, 0.0, 1.0);
// A survey holds the light that leaves a surface: without fog, and without highlights, which only one eye sees.
var<private> survey: bool = false;
var<private> gloss: f32 = 1.0;
fn to_camera(v: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(dot(cam.cam_rot[0].xyz, v), dot(cam.cam_rot[1].xyz, v), dot(cam.cam_rot[2].xyz, v));
}
// The side of a surface that the camera sees.
fn seen_side(n: vec3<f32>, place: vec3<f32>, perspective: bool) -> vec3<f32> {
    let eye = select(vec3<f32>(0.0, 0.0, 1.0), -place, perspective);
    return normalize(select(-n, n, dot(n, eye) >= 0.0));
}
fn surveyed(at: vec3<f32>, world_n: vec3<f32>, light: vec3<f32>) -> vec4<u32> {
    let place = to_camera(at);
    let n = seen_side(to_camera(world_n), place, near_setting(3u).z > 0.5);
    // A depth of 0 stands for nothing, and a flat view can hold a surface at just that.
    let depth = select(-place.z, 1e-6, place.z == 0.0);
    return pack_near(Near(depth, n, light, 1.0));
}
// Reads the four nearest pixels of the smaller survey, each as far as it shows the same surface.
fn near_at(at: vec3<f32>, world_n: vec3<f32>) -> vec4<f32> {
    let none = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    let setting = near_setting(1u);
    if (setting.z < 0.5) { return none; }
    let lens = near_setting(3u);
    let place = to_camera(at);
    let n = seen_side(to_camera(world_n), place, lens.z > 0.5);
    let clip = cam.view_proj * vec4<f32>(at, 1.0);
    let ndc = clip.xy / clip.w;
    let p = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5) * setting.xy - 0.5;
    let first = floor(p);
    let part = p - first;
    let pixel = 2.0 * lens.y / setting.y * select(1.0, -place.z, lens.z > 0.5);
    let slack = 3.0 * pixel;
    var sum = vec4<f32>(0.0);
    var total = 0.0;
    var closest = none;
    var least = setting.w;
    for (var i = 0u; i < 4u; i = i + 1u) {
        let corner = vec2<f32>(f32(i & 1u), f32(i >> 1u));
        let q = clamp(first + corner, vec2<f32>(0.0), setting.xy - 1.0);
        let there = load_near(q, setting.xy);
        if (there.depth == 0.0) { continue; }
        let value = vec4<f32>(there.light, there.open);
        let off = abs(there.depth + place.z);
        if (off < least) {
            least = off;
            closest = value;
        }
        let beside = place_near(q + 0.5, min(there.depth, 1e6), setting.xy, lens) - place;
        let share = mix(1.0 - part, part, corner);
        let same = max(1.0 - abs(dot(n, beside)) / slack, 0.0) * smoothstep(0.5, 0.9, dot(n, there.n));
        let weight = share.x * share.y * same;
        sum = sum + value * weight;
        total = total + weight;
    }
    let found = select(closest, sum / max(total, 1e-6), total > 1e-3);
    let strength = near_setting(2u);
    return vec4<f32>(found.rgb * strength.y, mix(1.0, found.a, strength.x));
}
