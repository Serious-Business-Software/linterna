// Light that goes into a surface and comes out again nearby: skin, wax, leaves. `subsurface.rs` puts this into the
// shaders of models. Everything is for red, green and blue apart, because each goes a different way in.
const PI: f32 = 3.14159265;
// How far past the edge of light the deepest colour goes, as the cosine of an angle. It would depend on how curved the
// surface is, but what a pixel can know of that changes from triangle to triangle, and they would show.
const EDGE: f32 = 0.15;
// The normal without what is finer than the deepest colour spreads.
var<private> soft_n: vec3<f32>;
fn unpack_normal(s: vec3<f32>) -> vec3<f32> {
    let xy = s.rg * 2.0 - 1.0;
    return select(s * 2.0 - 1.0, vec3<f32>(xy, sqrt(max(1.0 - dot(xy, xy), 0.0))), draw.tex_flags.z > 0.5);
}
fn deepest() -> f32 { return max(max(draw.inside.x, draw.inside.y), max(draw.inside.z, 1e-6)); }
// How deep each colour goes as a share of the deepest one.
fn depth_share() -> vec3<f32> { return draw.inside.xyz / deepest(); }
// The normal map as light in the surface blurs it.
fn soften(at: vec3<f32>, uv: vec2<f32>) -> vec3<f32> {
    let size = vec2<f32>(textureDimensions(n_tex));
    let step = max(length(dpdx(at)) + length(dpdy(at)), 1e-9);
    let texels = length(dpdx(uv) * size) + length(dpdy(uv) * size);
    let level = log2(max(max(texels * 0.5, deepest() * texels / step), 1.0));
    return unpack_normal(textureSampleLevel(n_tex, mat_samp, uv, min(level, 5.0)).rgb);
}
// max(x, 0) with a round corner that is `w` wide to both sides.
fn ramp(x: vec3<f32>, w: vec3<f32>) -> vec3<f32> {
    let y = max(x + w, vec3<f32>(0.0));
    return select(y * y / (4.0 * w), x, x > w);
}
fn inside_ao(ao: f32) -> vec3<f32> {
    return pow(vec3<f32>(max(ao, 1e-3)), 1.0 - 0.25 * depth_share());
}
// One of `count` places on the way to the light: how far in it is, and the share of each colour for which it stands.
struct Way { in: f32, share: vec3<f32>, aside: vec2<f32> }
fn way_in(i: f32, count: f32) -> Way {
    let less = deepest() / max(draw.inside.xyz, vec3<f32>(1e-6));
    // A power of 0 is not 0 on every device.
    let left = max(vec2<f32>(count - i, count - i - 1.0) / count, vec2<f32>(1e-6));
    let share = pow(vec3<f32>(left.x), less) - pow(vec3<f32>(left.y), less);
    let angle = i * 2.3999632;
    let aside = vec2<f32>(cos(angle), sin(angle)) * sqrt((i + 0.5) / count);
    return Way(-deepest() * log(1.0 - (i + 0.5) / count), share, aside);
}
// A map whose texels are larger than light goes in cannot tell how thick anything is.
fn fine_enough(texel: f32) -> f32 { return clamp(2.0 - texel / (2.0 * deepest()), 0.0, 1.0); }
fn wants_way_in(vis: f32, l: vec3<f32>) -> bool {
    return draw.inside_tint.w > 0.5 && (vis < 0.999 || dot(soft_n, l) < EDGE);
}
// Where to look a place up. One that the light just passes is next to texels that hold nothing, which would make it look
// thin, so it goes in from that edge. What faces away from the light or to it stays.
fn off_the_edge(at: vec3<f32>, l: vec3<f32>, texel: f32) -> vec3<f32> {
    return at - (soft_n - l * dot(soft_n, l)) * (2.0 * texel);
}
// The share of the sun that reaches a place through what is in front of it.
fn sun_inside(at: vec3<f32>, l: vec3<f32>, vis: f32) -> vec3<f32> {
    let texel = env.shadow_params.z * 0.5;
    let fine = fine_enough(texel);
    if (env.shadow_params.x < 0.5 || fine <= 0.0 || !wants_way_in(vis, l)) { return vec3<f32>(0.0); }
    let here = (env.shadow_vp * vec4<f32>(off_the_edge(at, l, texel), 1.0)).xyz;
    let uv = vec2<f32>(here.x * 0.5 + 0.5, 0.5 - here.y * 0.5);
    if (any(abs(here.xy) >= vec2<f32>(1.0)) || here.z <= 0.0 || here.z >= 1.0) { return vec3<f32>(0.0); }
    let nearer = (env.shadow_vp * vec4<f32>(l, 0.0)).z;
    var sum = vec3<f32>(0.0);
    for (var i = 0.0; i < draw.inside_tint.w; i = i + 1.0) {
        let way = way_in(i, draw.inside_tint.w);
        let tap = uv + way.aside * env.shadow_params.y;
        sum = sum + way.share * textureSampleCompareLevel(shadow_tex, shadow_samp, tap, here.z + nearer * (way.in + texel));
    }
    return sum * fine;
}
fn inside_light(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, rad: vec3<f32>, vis: f32, inside: vec3<f32>, albedo: vec3<f32>, f0: vec3<f32>, rough: f32, metal: f32, toon: bool) -> vec3<f32> {
    if (toon) { return eval_light(n, v, l, rad * vis, albedo, f0, rough, metal, toon); }
    let soft = dot(soft_n, l);
    let share = depth_share();
    let x = mix(vec3<f32>(dot(n, l)), vec3<f32>(soft), 0.8 * share);
    let front = ramp(x, max(EDGE * share, vec3<f32>(0.01))) * max(vec3<f32>(vis), inside);
    let back = ramp(vec3<f32>(-soft), vec3<f32>(0.3)) * inside * draw.inside_tint.rgb * draw.inside.w;
    // What is seen against the light mirrors more of it, but that is not taken from what comes through from behind.
    let edge = clamp(1.0 - max(dot(v + l, v), 0.0) / max(length(v + l), 1e-4), 0.0, 1.0);
    let kept = (vec3<f32>(1.0) - f0) * (1.0 - metal);
    return eval_light(n, v, l, rad * vis, vec3<f32>(0.0), f0, rough, metal, toon) + kept * albedo / PI * rad * (front * (1.0 - pow(edge, 5.0)) + back);
}
