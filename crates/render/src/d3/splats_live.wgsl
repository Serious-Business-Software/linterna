// What `splats.wgsl` calls when a cloud takes the light of the scene or follows bones; `splat_live_gpu.rs` puts the two
// together. `cloud.look` is how much of its own light shows, how strong that of the scene is, then 1 for lit and for posed.
// `cloud.gloss` is 0 for matt, 1 for the same gloss all over or 2 for that of each splat, then the roughness and metal of 1.
// Texels at the places of the splats: which way each faces, its four joints, the weights of the last three, and its
// roughness, its metal and a 1, or 0 for one without.
@group(2) @binding(1) var extras: texture_2d<u32>;
// Three texels to a joint: the rows of its matrix, from where the splats were captured to where they are.
@group(2) @binding(2) var bones: texture_2d<u32>;
@group(3) @binding(0) var shadow_tex: texture_depth_2d;
@group(3) @binding(1) var shadow_samp: sampler_comparison;

// How the splat that was read last is turned and stretched.
var<private> turned: mat3x3<f32>;
// What `light_on` leaves for a glossy splat: all of its light, which is not a multiple of its colour.
var<private> shine: vec3<f32>;

struct Gloss { on: bool, rough: f32, metal: f32, albedo: vec3<f32>, eye: vec3<f32> }

fn extra(id: u32) -> vec4<u32> {
    return textureLoad(extras, vec2<u32>(id % 2048u, id / 2048u), 0);
}
fn bone_row(joint: u32, row: u32) -> vec4<f32> {
    return bitcast<vec4<f32>>(textureLoad(bones, vec2<u32>(joint * 3u + row, 0u), 0));
}
// From where a splat was captured to where its bones have it.
fn bend(id: u32) -> mat4x4<f32> {
    var x = vec4<f32>(1.0, 0.0, 0.0, 0.0);
    var y = vec4<f32>(0.0, 1.0, 0.0, 0.0);
    var z = vec4<f32>(0.0, 0.0, 1.0, 0.0);
    if (cloud.look.w > 0.5) {
        let word = extra(id);
        let rest = vec3<f32>(vec3<u32>(word.z, word.z >> 10u, word.z >> 20u) & vec3<u32>(1023u)) / 1023.0;
        let parts = vec4<f32>(1.0 - rest.x - rest.y - rest.z, rest);
        x = vec4<f32>(0.0);
        y = x;
        z = x;
        for (var i = 0u; i < 4u; i = i + 1u) {
            if (i > 0u && parts[i] <= 0.0) { continue; }
            let joint = (word.y >> (8u * i)) & 255u;
            x = x + bone_row(joint, 0u) * parts[i];
            y = y + bone_row(joint, 1u) * parts[i];
            z = z + bone_row(joint, 2u) * parts[i];
        }
    }
    return transpose(mat4x4<f32>(x, y, z, vec4<f32>(0.0, 0.0, 0.0, 1.0)));
}
// Across which plane a splat lies, without which side is its outside, and from 0 to 1 how sure that is.
fn facing_of(id: u32) -> vec4<f32> {
    let word = extra(id).x;
    let fold = (vec2<f32>(byte(word, 0u), byte(word, 8u)) - 128.0) / 127.0;
    let high = 1.0 - abs(fold.x) - abs(fold.y);
    let other = (1.0 - abs(fold.yx)) * select(vec2<f32>(-1.0), vec2<f32>(1.0), fold >= vec2<f32>(0.0));
    let n = vec3<f32>(select(fold, other, high < 0.0), high);
    // Planes do not turn with what is stretched, but with the areas of its sides.
    let m = turned;
    let there = cross(m[1], m[2]) * n.x + cross(m[2], m[0]) * n.y + cross(m[0], m[1]) * n.z;
    let size = length(there);
    let known = size > 1e-30;
    return vec4<f32>(select(vec3<f32>(0.0, 0.0, 1.0), there / max(size, 1e-30), known), select(0.0, byte(word, 16u) / 255.0, known));
}
// How much of the sun is not kept from a splat by something else. `n` is its side towards the sun.
fn sun_on(s: Splat, n: vec3<f32>, l: vec3<f32>) -> f32 {
    if (env.shadow_params.x < 0.5) { return 1.0; }
    // It is out of its own shadow, and mostly out of that of the splats that make one surface with it.
    let deep = 2.0 * length(vec3<f32>(dot(l, s.a), dot(l, s.b), dot(l, s.c))) + cloud.size.w;
    let start = s.at + n * (env.shadow_params.z * 1.25) + l * deep;
    let there = env.shadow_vp * vec4<f32>(start, 1.0);
    let uv = vec2<f32>(there.x * 0.5 + 0.5, 0.5 - there.y * 0.5);
    let depth = there.z / there.w;
    if (any(uv <= vec2<f32>(0.0)) || any(uv >= vec2<f32>(1.0)) || depth <= 0.0 || depth >= 1.0) { return 1.0; }
    let d = env.shadow_params.y * max(0.5, env.shadow_params.w * 0.7);
    return 0.25 * (
        textureSampleCompareLevel(shadow_tex, shadow_samp, uv + vec2<f32>(-d, -d), depth)
        + textureSampleCompareLevel(shadow_tex, shadow_samp, uv + vec2<f32>(d, -d), depth)
        + textureSampleCompareLevel(shadow_tex, shadow_samp, uv + vec2<f32>(-d, d), depth)
        + textureSampleCompareLevel(shadow_tex, shadow_samp, uv + vec2<f32>(d, d), depth)
    );
}
// How much of a light from `l` a splat takes that faces `n.xyz`, or the other way as far as `n.w` is less than 1. One that
// faces no way takes what a ball does on average.
fn takes(n: vec4<f32>, sure: f32, l: vec3<f32>) -> f32 {
    let side = dot(n.xyz, l);
    return mix(0.25, mix(max(-side, 0.0), max(side, 0.0), n.w), sure);
}
fn gloss_of(id: u32, s: Splat, eye: vec3<f32>) -> Gloss {
    let word = extra(id).w;
    let own = vec3<f32>(f32(word >> 16u), byte(word, 0u) / 255.0, byte(word, 8u) / 255.0);
    let g = select(cloud.gloss.xyz, own, cloud.gloss.x > 1.5);
    // The ways that the splats of a scan face are not even enough for a mirror.
    return Gloss(g.x > 0.5, clamp(g.y, 0.3, 1.0), clamp(g.z, 0.0, 1.0), linear(s.color.rgb) * cloud.tint.rgb, eye);
}
// What a glossy splat sends to the eye of a light of strength `rad` from `l`, with sides as in `takes`. What faces no way
// is matt.
fn gleam(g: Gloss, n: vec4<f32>, sure: f32, l: vec3<f32>, rad: vec3<f32>) -> vec3<f32> {
    let f0 = mix(vec3<f32>(0.04), g.albedo, g.metal);
    let matt = g.albedo * rad / 3.14159265;
    // Straight behind a splat there is no way between the light and the eye, so nothing shines.
    if (dot(g.eye, l) < -0.999) { return matt * takes(n, sure, l); }
    let back = eval_light(-n.xyz, g.eye, l, rad, g.albedo, f0, g.rough, g.metal, false);
    let front = eval_light(n.xyz, g.eye, l, rad, g.albedo, f0, g.rough, g.metal, false);
    return mix(matt * 0.25, mix(back, front, n.w), sure);
}
// The light on a splat as a matt mesh takes it, times which its colour is. That of a glossy one is 0 and goes to `shine`.
fn light_on(id: u32, s: Splat) -> vec3<f32> {
    if (cloud.look.z < 0.5) { return vec3<f32>(1.0); }
    let at = s.at;
    let facing = facing_of(id);
    let sure = facing.w;
    // What is seen of a surface is its outside. Where a splat is seen from its edge, it is a little of both.
    let perspective = abs(cam.view_proj[0].w) + abs(cam.view_proj[1].w) + abs(cam.view_proj[2].w) > 0.0;
    let eye = select(cam.cam_rot[2].xyz, -at / max(length(at), 1e-6), perspective);
    let n = vec4<f32>(facing.xyz, smoothstep(-0.2, 0.2, dot(facing.xyz, eye)));
    let up = n.y * (2.0 * n.w - 1.0) * sure;
    if (env.dir_hemi[0].w < 0.5 && env.dir_hemi[3].w < 0.5) {
        let soft = 0.25 * takes(n, sure, normalize(vec3<f32>(0.35, 0.75, 0.55)));
        return cloud.look.x + cloud.look.y * (env.dir_hemi[2].rgb * env.dir_hemi[2].w + vec3<f32>(soft));
    }
    let sky = mix(env.dir_hemi[3].rgb, env.dir_hemi[2].rgb, up * 0.5 + 0.5) * env.dir_hemi[2].w;
    let g = gloss_of(id, s, eye);
    var sum = vec3<f32>(0.0);
    var bright = vec3<f32>(0.0);
    if (env.dir_hemi[0].w > 0.5) {
        let l = normalize(-env.dir_hemi[0].xyz);
        let part = takes(n, sure, l);
        if (part > 0.0 || g.on) {
            let side = select(-n.xyz, n.xyz, dot(n.xyz, l) >= 0.0);
            let sun = sun_on(s, side, l);
            sum = env.dir_hemi[1].rgb * (env.dir_hemi[1].w * part * sun);
            if (g.on) { bright = gleam(g, n, sure, l, env.dir_hemi[1].rgb * (env.dir_hemi[1].w * sun)); }
        }
    }
    for (var i: u32 = 0u; i < 8u; i = i + 1u) {
        if (f32(i) >= env.dir_hemi[3].w) { break; }
        let to = env.point_pos[i].xyz - at;
        let d = length(to);
        let l = to / max(d, 1e-4);
        let far = clamp(d / max(env.point_pos[i].w, 1e-3), 0.0, 1.0);
        let win = max(1.0 - far * far * far * far, 0.0);
        var near = win * win / (d * d + 1.0);
        if (env.spot_extra[i].y > 0.5) {
            let inner = env.spot_dir[i].w;
            let outer = env.spot_extra[i].x;
            let inside = dot(-l, normalize(env.spot_dir[i].xyz)) - outer;
            near = near * clamp(inside / max(inner - outer, 1e-4), 0.0, 1.0);
        }
        sum = sum + env.point_color[i].rgb * (env.point_color[i].w * near * takes(n, sure, l));
        if (g.on) { bright = bright + gleam(g, n, sure, l, env.point_color[i].rgb * (env.point_color[i].w * near)); }
    }
    if (g.on) {
        let seen = select(-n.xyz, n.xyz, dot(n.xyz, eye) >= 0.0);
        let mirrored = eval_ibl_spec(seen, eye, mix(vec3<f32>(0.04), g.albedo, g.metal), g.rough, 1.0) * sure;
        let around = g.albedo * sky * (1.0 - g.metal * 0.75 * sure);
        shine = g.albedo * cloud.look.x + cloud.look.y * (bright + around + mirrored);
        return vec3<f32>(0.0);
    }
    return cloud.look.x + cloud.look.y * (sum / 3.14159265 + sky);
}
