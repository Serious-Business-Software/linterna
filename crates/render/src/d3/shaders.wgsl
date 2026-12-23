struct CameraUniform { view_proj: mat4x4<f32>, cam_rot: mat4x4<f32>, params: vec4<f32> }
struct LightsEnvUniform {
    dir_hemi: array<vec4<f32>, 4>,
    point_pos: array<vec4<f32>, 8>,
    point_color: array<vec4<f32>, 8>,
    fog_sky: array<vec4<f32>, 4>,
}
struct DrawUniform {
    model: mat4x4<f32>,
    normal_cols: array<vec4<f32>, 3>,
    base_color: vec4<f32>,
    emissive: vec4<f32>,
    params: vec4<f32>,
}
@group(0) @binding(0) var<uniform> cam: CameraUniform;
@group(0) @binding(1) var<uniform> env: LightsEnvUniform;
@group(1) @binding(0) var<uniform> draw: DrawUniform;
struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_n: vec3<f32>,
    @location(2) uv: vec2<f32>,
}
@vertex
fn vs_main(@location(0) pos: vec3<f32>, @location(1) normal: vec3<f32>, @location(2) uv: vec2<f32>) -> VsOut {
    let wp = draw.model * vec4<f32>(pos, 1.0);
    let n = draw.normal_cols[0].xyz * normal.x + draw.normal_cols[1].xyz * normal.y + draw.normal_cols[2].xyz * normal.z;
    return VsOut(cam.view_proj * wp, wp.xyz, normalize(n), uv);
}
@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    if (draw.params.w > 1.5) {
        return vec4<f32>(draw.base_color.rgb + draw.emissive.rgb, draw.base_color.a);
    }
    let amb = env.dir_hemi[2].rgb * env.dir_hemi[2].w;
    let ndl = max(dot(normalize(in.world_n), normalize(vec3<f32>(0.35, 0.75, 0.55))), 0.0);
    let rgb = draw.base_color.rgb * (amb + vec3<f32>(0.25 * ndl)) + draw.emissive.rgb;
    return vec4<f32>(rgb, draw.base_color.a);
}
