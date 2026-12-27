struct CameraUniform { view_proj: mat4x4<f32>, cam_rot: mat4x4<f32>, params: vec4<f32> }
// One cloud. `texture` is the size of its pages; `look` is the light's strength, then 1 for glowing.
struct CloudUniform { texture: vec4<f32>, look: vec4<f32> }
@group(0) @binding(0) var<uniform> cam: CameraUniform;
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
}
fn linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}
// From a particle at `at` to the camera. An orthographic camera looks the same way everywhere.
fn to_eye(at: vec3<f32>) -> vec3<f32> {
    let perspective = cam.params.x != 0.0 && dot(at, at) > 1e-8;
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
@vertex
fn vs_main(@builtin(vertex_index) vi: u32, p: Particle) -> VsOut {
    let q = vec2<f32>(select(-1.0, 1.0, vi == 1u || vi == 2u || vi == 4u), select(-1.0, 1.0, vi >= 2u && vi != 3u));
    let out_by = corner(p, q);
    let at = p.place.xyz + out_by;
    let rgb = linear(p.color.rgb) * cloud.look.x;
    let uv = (vec2<f32>(p.rect.xy) + vec2<f32>(q.x * 0.5 + 0.5, 0.5 - q.y * 0.5) * vec2<f32>(p.rect.zw)) / cloud.texture.xy;
    return VsOut(
        cam.view_proj * vec4<f32>(at, 1.0),
        uv,
        p.page,
        vec4<f32>(rgb, p.color.a),
    );
}
@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let tex = textureSample(pages, samp, in.uv, in.page);
    let a = tex.a * in.color.a;
    // Adding light and covering are one blend: light has no alpha of its own.
    return vec4<f32>(tex.rgb * in.color.rgb * a, a * (1.0 - cloud.look.y));
}
