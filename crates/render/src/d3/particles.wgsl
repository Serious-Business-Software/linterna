struct CameraUniform { view_proj: mat4x4<f32>, cam_rot: mat4x4<f32>, params: vec4<f32> }
struct LightsEnvUniform { dir_hemi: array<vec4<f32>, 4>, point_pos: array<vec4<f32>, 8>, point_color: array<vec4<f32>, 8>, spot_dir: array<vec4<f32>, 8>, spot_extra: array<vec4<f32>, 8>, fog_sky: array<vec4<f32>, 5>, shadow_vp: mat4x4<f32>, shadow_params: vec4<f32> }
// One cloud. `texture` is the size of its pages, then 1 for a perspective camera; `look` is the light's strength, then 1 for each of glowing and lit;
// `floor` is its height, the distance over which particles fade above it, and 1 when there is one; `id` is its colour in the
// diagnostic pass that names items.
struct CloudUniform { texture: vec4<f32>, look: vec4<f32>, floor: vec4<f32>, id: vec4<f32> }
@group(0) @binding(0) var<uniform> cam: CameraUniform;
@group(0) @binding(1) var<uniform> env: LightsEnvUniform;
@group(1) @binding(0) var<uniform> cloud: CloudUniform;
@group(2) @binding(0) var pages: texture_2d_array<f32>;
@group(2) @binding(1) var samp: sampler;
struct Particle {
    @location(0) place: vec4<f32>,
    @location(1) axis: vec4<f32>,
    @location(2) color: vec4<f32>,
    @location(3) rect: vec4<u32>,
    @location(4) page: u32,
}
struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) page: u32,
    @location(2) color: vec4<f32>,
    @location(3) fog: vec4<f32>,
    @location(4) height: f32,
}
fn linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}
// From a particle at `at` to the camera. An orthographic camera looks the same way everywhere.
fn to_eye(at: vec3<f32>) -> vec3<f32> {
    let perspective = cloud.texture.z > 0.5 && dot(at, at) > 1e-8;
    return select(cam.cam_rot[2].xyz, normalize(-at), perspective);
}
// The corner `q`, from -1 to 1, relative to the particle's middle.
fn corner(p: Particle, q: vec2<f32>) -> vec3<f32> {
    let half = p.place.w;
    let right = cam.cam_rot[0].xyz;
    let up = cam.cam_rot[1].xyz;
    if (dot(p.axis.xyz, p.axis.xyz) > 1e-10) {
        // A streak lies along its movement as the camera sees it. Seen from the end, it is a dot.
        let eye = to_eye(p.place.xyz);
        let seen = p.axis.xyz - eye * dot(p.axis.xyz, eye);
        let reach = length(seen);
        let along = select(up, seen / max(reach, 1e-6), reach > 1e-5);
        return cross(along, eye) * (q.x * half) + along * (q.y * (reach + half));
    }
    let tall = half * f32(p.rect.w) / f32(max(p.rect.z, 1u));
    let c = cos(p.axis.w);
    let s = sin(p.axis.w);
    let flat_at = vec2<f32>(q.x * half, q.y * tall);
    return right * (flat_at.x * c - flat_at.y * s) + up * (flat_at.x * s + flat_at.y * c);
}
// How much light from `l` reaches the side facing `n`: some all the way round, since light goes through smoke.
fn wrap(n: vec3<f32>, l: vec3<f32>) -> f32 {
    let side = dot(n, l) * 0.5 + 0.5;
    return side * side;
}
// The light on the side of a particle facing `n`.
fn light_on(at: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    let sky = mix(env.dir_hemi[3].rgb, env.dir_hemi[2].rgb, n.y * 0.5 + 0.5) * env.dir_hemi[2].w;
    if (env.dir_hemi[0].w < 0.5 && env.dir_hemi[3].w < 0.5) {
        let soft = 0.25 * wrap(n, normalize(vec3<f32>(0.35, 0.75, 0.55)));
        return env.dir_hemi[2].rgb * env.dir_hemi[2].w + vec3<f32>(soft);
    }
    var sum = vec3<f32>(0.0);
    if (env.dir_hemi[0].w > 0.5) {
        sum = env.dir_hemi[1].rgb * (env.dir_hemi[1].w * wrap(n, normalize(-env.dir_hemi[0].xyz)));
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
        sum = sum + env.point_color[i].rgb * (env.point_color[i].w * near * wrap(n, l));
    }
    return sum / 3.14159265 + sky;
}
// How much fog is in front of `at`, as the other 3D shaders reckon it.
fn fog_at(at: vec3<f32>) -> f32 {
    let thin = exp(-max(at.y, 0.0) * max(env.fog_sky[1].y, 0.0));
    let deep = max(length(at) - env.fog_sky[1].x, 0.0);
    return clamp(1.0 - exp(-max(env.fog_sky[0].w, 0.0) * deep * thin), 0.0, 1.0);
}
// The corner of the square that vertex `vi` is.
fn square(vi: u32) -> vec2<f32> {
    return vec2<f32>(select(-1.0, 1.0, vi == 1u || vi == 2u || vi == 4u), select(-1.0, 1.0, vi >= 2u && vi != 3u));
}
fn uv_at(p: Particle, q: vec2<f32>) -> vec2<f32> {
    return (vec2<f32>(p.rect.xy) + vec2<f32>(q.x * 0.5 + 0.5, 0.5 - q.y * 0.5) * vec2<f32>(p.rect.zw)) / cloud.texture.xy;
}
@vertex
fn vs_main(@builtin(vertex_index) vi: u32, p: Particle) -> VsOut {
    let q = square(vi);
    let out_by = corner(p, q);
    let at = p.place.xyz + out_by;
    var rgb = linear(p.color.rgb) * cloud.look.x;
    if (cloud.look.z > 0.5) {
        let n = normalize(cam.cam_rot[2].xyz + out_by / max(p.place.w, 1e-4) * 1.4);
        rgb = rgb * light_on(p.place.xyz, n);
    }
    // One right in front of the camera fades, rather than filling the picture and then vanishing.
    let ahead = -dot(p.place.xyz, cam.cam_rot[2].xyz) / max(p.place.w * 1.5, 1e-4);
    let alpha = p.color.a * select(1.0, clamp(ahead, 0.0, 1.0), cloud.texture.z > 0.5);
    let fog = fog_at(p.place.xyz);
    let glowing = cloud.look.y;
    return VsOut(
        cam.view_proj * vec4<f32>(at, 1.0),
        uv_at(p, q),
        p.page,
        vec4<f32>(rgb * (1.0 - fog), alpha),
        vec4<f32>(env.fog_sky[0].rgb * (fog * (1.0 - glowing)), 1.0 - glowing),
        at.y,
    );
}
@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let tex = textureSample(pages, samp, in.uv, in.page);
    let above = clamp((in.height - cloud.floor.x) / max(cloud.floor.y, 1e-4), 0.0, 1.0);
    let a = tex.a * in.color.a * select(1.0, above, cloud.floor.z > 0.5);
    // Adding light and covering are one blend: light has no alpha of its own.
    return vec4<f32>((tex.rgb * in.color.rgb + in.fog.rgb) * a, a * in.fog.a);
}
struct AovOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) page: u32,
    @location(2) alpha: f32,
    @location(3) at: vec3<f32>,
    @location(4) facing: vec3<f32>,
    @location(5) corner: vec2<f32>,
}
// The diagnostic passes, as in `aov.rs`: `cam.params` is the pass and the depths it spans, and there are no lights.
@vertex
fn vs_aov(@builtin(vertex_index) vi: u32, p: Particle) -> AovOut {
    let q = square(vi);
    let at = p.place.xyz + corner(p, q);
    return AovOut(cam.view_proj * vec4<f32>(at, 1.0), uv_at(p, q), p.page, p.color.a, at, to_eye(p.place.xyz), q);
}
@fragment
fn fs_aov(in: AovOut) -> @location(0) vec4<f32> {
    let pass_kind = cam.params.x;
    let alpha = textureSample(pages, samp, in.uv, in.page).a * in.alpha;
    let edge = max(abs(in.corner.x), abs(in.corner.y));
    // What can hardly be seen is not there. The wireframe shows each particle's square.
    let wires = pass_kind > 2.5;
    if ((wires && edge < 0.9) || (!wires && alpha < 0.1)) { discard; }
    if (pass_kind < 0.5) {
        let depth = -dot(cam.cam_rot[2].xyz, in.at);
        let t = clamp((depth - cam.params.y) / max(cam.params.z - cam.params.y, 1e-5), 0.0, 1.0);
        let v = u32(floor(t * 16777215.0 + 0.5));
        return vec4<f32>(f32((v >> 16u) & 255u) / 255.0, f32((v >> 8u) & 255u) / 255.0, f32(v & 255u) / 255.0, 1.0);
    }
    if (pass_kind < 1.5) { return vec4<f32>(normalize(in.facing) * 0.5 + 0.5, 1.0); }
    if (pass_kind < 2.5) { return cloud.id; }
    return vec4<f32>(1.0);
}
