struct CameraUniform { view_proj: mat4x4<f32>, cam_rot: mat4x4<f32>, params: vec4<f32> }
struct LightsEnvUniform { dir_hemi: array<vec4<f32>, 4>, points: array<vec4<f32>, 32>, fog_sky: array<vec4<f32>, 5>, shadow_vp: mat4x4<f32>, shadow_params: vec4<f32> }
// One cloud. `size` is the picture in pixels, then how much larger than its own size a splat is drawn.
// `shadow` is the same for the shadow map, and `id` the colour in the picture of ids.
struct CloudUniform { model: mat4x4<f32>, size: vec4<f32>, tint: vec4<f32>, shadow: vec4<f32>, id: vec4<f32> }
@group(0) @binding(0) var<uniform> cam: CameraUniform;
@group(0) @binding(1) var<uniform> env: LightsEnvUniform;
@group(1) @binding(0) var<uniform> cloud: CloudUniform;
// Blocks of 256 texels: where the block is, then its splats, packed as in `assets3d::splats`.
@group(2) @binding(0) var splats: texture_2d<u32>;

// A splat is drawn out to the square root of 8 standard deviations.
const REACH: f32 = 2.8284271;

struct Splat {
    // Its middle, from the camera.
    at: vec3<f32>,
    // Its three half axes, one standard deviation long.
    a: vec3<f32>,
    b: vec3<f32>,
    c: vec3<f32>,
    color: vec4<f32>,
}
// A splat in a picture: an ellipse.
struct Ellipse {
    clip: vec4<f32>,
    // Where in the ellipse the corner is, whose edge is 1 from its middle.
    q: vec2<f32>,
    // The place on the splat that is behind the corner.
    at: vec3<f32>,
}
struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) q: vec2<f32>,
    @location(1) @interpolate(flat) color: vec4<f32>,
}

fn linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}
fn texel(id: u32) -> vec4<u32> {
    return textureLoad(splats, vec2<u32>(id % 2048u, id / 2048u), 0);
}
fn byte(word: u32, shift: u32) -> f32 {
    return f32((word >> shift) & 255u);
}
// How much fog is in front of `at`, as the other 3D shaders reckon it.
fn fog_at(at: vec3<f32>) -> f32 {
    let thin = exp(-max(at.y, 0.0) * max(env.fog_sky[1].y, 0.0));
    let deep = max(length(at) - env.fog_sky[1].x, 0.0);
    return clamp(1.0 - exp(-max(env.fog_sky[0].w, 0.0) * deep * thin), 0.0, 1.0);
}
fn read_splat(id: u32) -> Splat {
    let block = texel(id - id % 256u);
    let word = texel(id);
    let place = vec3<f32>(vec3<u32>(word.x, word.x >> 16u, word.y) & vec3<u32>(0x7FFFu));
    let local = bitcast<vec3<f32>>(block.xyz) + bitcast<f32>(block.w) * place;
    // The turn without its largest part, which follows from the others.
    let three = (vec3<f32>(byte(word.y, 16u), byte(word.y, 24u), byte(word.z, 0u)) - 128.0) / 127.0 * 0.70710678;
    let one = sqrt(max(1.0 - dot(three, three), 0.0));
    let left_out = ((word.x >> 15u) & 1u) + ((word.x >> 31u) << 1u);
    var q = vec4<f32>(three, one);
    if (left_out == 0u) { q = vec4<f32>(one, three); }
    if (left_out == 1u) { q = vec4<f32>(three.x, one, three.yz); }
    if (left_out == 2u) { q = vec4<f32>(three.xy, one, three.z); }
    let size = exp(vec3<f32>(byte(word.z, 8u), byte(word.z, 16u), byte(word.z, 24u)) / 16.0 - 10.0);
    let x = vec3<f32>(1.0 - 2.0 * (q.y * q.y + q.z * q.z), 2.0 * (q.x * q.y + q.z * q.w), 2.0 * (q.x * q.z - q.y * q.w));
    let y = vec3<f32>(2.0 * (q.x * q.y - q.z * q.w), 1.0 - 2.0 * (q.x * q.x + q.z * q.z), 2.0 * (q.y * q.z + q.x * q.w));
    let z = vec3<f32>(2.0 * (q.x * q.z + q.y * q.w), 2.0 * (q.y * q.z - q.x * q.w), 1.0 - 2.0 * (q.x * q.x + q.y * q.y));
    let m = mat3x3<f32>(cloud.model[0].xyz, cloud.model[1].xyz, cloud.model[2].xyz);
    let color = vec4<f32>(byte(word.w, 0u), byte(word.w, 8u), byte(word.w, 16u), byte(word.w, 24u)) / 255.0;
    return Splat((cloud.model * vec4<f32>(local, 1.0)).xyz, m * x * size.x, m * y * size.y, m * z * size.z, color);
}
// Corner `vi` of the rectangle around `s` in a picture of `size` pixels, whose edges are half the picture's away.
fn ellipse(s: Splat, view_proj: mat4x4<f32>, size: vec2<f32>, vi: u32) -> Ellipse {
    let clip = view_proj * vec4<f32>(s.at, 1.0);
    // Out of the picture: behind its far end.
    let nowhere = Ellipse(vec4<f32>(0.0, 0.0, 2.0, 1.0), vec2<f32>(0.0), s.at);
    if (clip.w <= 0.0 || clip.z < 0.0 || clip.z > clip.w || s.color.a <= 0.0) { return nowhere; }
    let middle = clip.xy / clip.w;
    // How the picture moves with the place, in pixels. Beside the picture this grows without bound, so it is taken at the
    // picture's edge.
    let edge = clamp(middle, vec2<f32>(-1.35), vec2<f32>(1.35));
    let row_x = vec3<f32>(view_proj[0].x, view_proj[1].x, view_proj[2].x);
    let row_y = vec3<f32>(view_proj[0].y, view_proj[1].y, view_proj[2].y);
    let row_w = vec3<f32>(view_proj[0].w, view_proj[1].w, view_proj[2].w);
    let dx = (row_x - edge.x * row_w) * (0.5 * size.x / clip.w);
    let dy = (row_y - edge.y * row_w) * (0.5 * size.y / clip.w);
    // The splat's three axes in the picture add up to an ellipse. As in training, its edge is blurred by a third of a
    // pixel, so that a thin one does not flicker.
    let ex = vec3<f32>(dot(dx, s.a), dot(dx, s.b), dot(dx, s.c));
    let ey = vec3<f32>(dot(dy, s.a), dot(dy, s.b), dot(dy, s.c));
    let xx = dot(ex, ex) + 0.3;
    let yy = dot(ey, ey) + 0.3;
    let xy = dot(ex, ey);
    let half_sum = 0.5 * (xx + yy);
    let half_gap = length(vec2<f32>(0.5 * (xx - yy), xy));
    let long = half_sum + half_gap;
    let short = max(half_sum - half_gap, 0.1);
    // Of the two ways to write the long axis the one that is not almost nothing.
    let one_way = vec2<f32>(xy, long - xx);
    let other_way = vec2<f32>(long - yy, xy);
    let axis = select(one_way, other_way, xx > yy);
    let along = select(vec2<f32>(1.0, 0.0), normalize(axis), dot(axis, axis) > 1e-12);
    let most = max(size.x, size.y);
    let radius = min(REACH * sqrt(vec2<f32>(long, short)), vec2<f32>(most));
    let q = vec2<f32>(f32(vi & 1u), f32(vi >> 1u)) * 2.0 - 1.0;
    let away = along * (q.x * radius.x) + vec2<f32>(-along.y, along.x) * (q.y * radius.y);
    // A flat splat seen at a slant is nearer on one side: the corner is where most of the splat behind it is.
    let area = max(xx * yy - xy * xy, 1e-6);
    let pull = vec2<f32>(yy * away.x - xy * away.y, xx * away.y - xy * away.x) / area;
    let part = ex * pull.x + ey * pull.y;
    let at = s.at + s.a * part.x + s.b * part.y + s.c * part.z;
    let there = view_proj * vec4<f32>(at, 1.0);
    let depth = select(clip.z / clip.w, clamp(there.z / there.w, 0.0, 1.0), there.w > 0.25 * clip.w);
    // One `w` for all corners, so that everything changes evenly over the picture.
    let place = middle + away * 2.0 / size;
    return Ellipse(vec4<f32>(place * clip.w, depth * clip.w, clip.w), q, at);
}
// What is left of a splat at `q`: e to the power of -4 at its edge.
fn cover(alpha: f32, q: vec2<f32>) -> f32 {
    return alpha * exp(-4.0 * dot(q, q));
}
fn grown(s: Splat, by: f32) -> Splat {
    return Splat(s.at, s.a * by, s.b * by, s.c * by, s.color);
}

@vertex
fn vs_main(@builtin(vertex_index) vi: u32, @location(0) id: u32) -> VsOut {
    let s = grown(read_splat(id), cloud.size.z);
    let e = ellipse(s, cam.view_proj, cloud.size.xy, vi);
    let rgb = mix(linear(s.color.rgb) * cloud.tint.rgb, env.fog_sky[0].rgb, fog_at(s.at));
    return VsOut(e.clip, e.q, vec4<f32>(rgb, s.color.a * cloud.tint.a));
}
@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    if (dot(in.q, in.q) > 1.0) { discard; }
    let alpha = cover(in.color.a, in.q);
    return vec4<f32>(in.color.rgb * alpha, alpha);
}

// Larger, but no thicker.
fn wider(s: Splat, by: f32) -> Splat {
    let long = vec3<f32>(dot(s.a, s.a), dot(s.b, s.b), dot(s.c, s.c));
    let thin = min(long.x, min(long.y, long.z));
    let grow = select(vec3<f32>(by), vec3<f32>(1.0), long <= vec3<f32>(thin));
    return Splat(s.at, s.a * grow.x, s.b * grow.y, s.c * grow.z, s.color);
}
struct SolidOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) q: vec2<f32>,
    @location(1) @interpolate(flat) alpha: f32,
}
// The shadow map, which knows there or not there: a splat is as large as the part that hides much of the light.
@vertex
fn vs_shadow(@builtin(vertex_index) vi: u32, @location(0) id: u32) -> SolidOut {
    let e = ellipse(wider(read_splat(id), cloud.shadow.z), env.shadow_vp, cloud.shadow.xy, vi);
    return SolidOut(e.clip, e.q, byte(texel(id).w, 24u) / 255.0 * cloud.tint.a);
}
@fragment
fn fs_shadow(in: SolidOut) {
    if (cover(in.alpha, in.q) < 0.3) { discard; }
}

struct AovOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) q: vec2<f32>,
    @location(1) @interpolate(flat) alpha: f32,
    @location(2) at: vec3<f32>,
    @location(3) @interpolate(flat) facing: vec3<f32>,
}
// The diagnostic passes, as in `aov.rs`: `cam.params` is the pass and the depths it spans, and there are no lights.
@vertex
fn vs_aov(@builtin(vertex_index) vi: u32, @location(0) id: u32) -> AovOut {
    let s = read_splat(id);
    let e = ellipse(s, cam.view_proj, cloud.size.xy, vi);
    // A splat faces along its shortest axis, across the other two.
    let long = vec3<f32>(dot(s.a, s.a), dot(s.b, s.b), dot(s.c, s.c));
    var across = cross(s.a, s.b);
    if (long.x < long.z && long.x <= long.y) { across = cross(s.b, s.c); }
    if (long.y < long.x && long.y < long.z) { across = cross(s.c, s.a); }
    // With a perspective camera `w` grows with the depth.
    let perspective = abs(cam.view_proj[0].w) + abs(cam.view_proj[1].w) + abs(cam.view_proj[2].w) > 0.0;
    let to_eye = select(cam.cam_rot[2].xyz, -s.at, perspective);
    let facing = select(across, -across, dot(across, to_eye) < 0.0);
    let size = length(facing);
    let normal = select(cam.cam_rot[2].xyz, facing / max(size, 1e-30), size > 1e-30);
    return AovOut(e.clip, e.q, s.color.a * cloud.tint.a, e.at, normal);
}
@fragment
fn fs_aov(in: AovOut) -> @location(0) vec4<f32> {
    let pass_kind = cam.params.x;
    // What can hardly be seen is not there. The wireframe shows the outline of each splat.
    let wires = pass_kind > 2.5;
    let q = dot(in.q, in.q);
    if (q > 1.0 || (wires && q < 0.8) || (!wires && cover(in.alpha, in.q) < 0.3)) { discard; }
    if (pass_kind < 0.5) {
        let depth = -dot(cam.cam_rot[2].xyz, in.at);
        let t = clamp((depth - cam.params.y) / max(cam.params.z - cam.params.y, 1e-5), 0.0, 1.0);
        let v = u32(floor(t * 16777215.0 + 0.5));
        return vec4<f32>(f32((v >> 16u) & 255u) / 255.0, f32((v >> 8u) & 255u) / 255.0, f32(v & 255u) / 255.0, 1.0);
    }
    if (pass_kind < 1.5) { return vec4<f32>(in.facing * 0.5 + 0.5, 1.0); }
    if (pass_kind < 2.5) { return cloud.id; }
    return vec4<f32>(1.0);
}
