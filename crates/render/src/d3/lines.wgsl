struct CameraUniform { view_proj: mat4x4<f32>, cam_rot: mat4x4<f32>, params: vec4<f32> }
@group(0) @binding(0) var<uniform> cam: CameraUniform;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) color: vec4<f32>,
}

fn linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

// A line on a surface is drawn a little nearer, so that the surface does not cover parts of it: by 1/256 of its distance
// in perspective, which leaves its place on the screen alone, and by 1/8192 of the depth of the view without.
fn nearer(pos: vec3<f32>, color: vec4<f32>, by: f32) -> VsOut {
    let flat_view = cam.view_proj[3][3] > 0.5;
    var clip = cam.view_proj * vec4<f32>(pos * select(1.0 - by, 1.0, flat_view), 1.0);
    clip.z -= select(0.0, by / 32.0, flat_view);
    return VsOut(clip, vec4<f32>(linear(color.rgb), color.a));
}

@vertex
fn vs_main(@location(0) pos: vec3<f32>, @location(1) color: vec4<f32>) -> VsOut {
    return nearer(pos, color, 1.0 / 256.0);
}

// The preview of a dig is pulled more. Between its corners the ground has other triangles in places.
@vertex
fn vs_preview(@location(0) pos: vec3<f32>, @location(1) color: vec4<f32>) -> VsOut {
    return nearer(pos, color, 1.0 / 64.0);
}

// What a dig would change. Its far sides are the walls of the hole, and show through the ground.
@fragment
fn fs_preview(in: VsOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    return vec4<f32>(in.color.rgb, in.color.a * select(0.5, 1.0, front));
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    return in.color;
}
