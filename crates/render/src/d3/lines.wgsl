// Crisp 3D Debug & Topology Wireframe Line Pass (Quad Flow, Edge Loops, Colliders & Bind Rigs)
struct CameraUniform {
    view_proj: mat4x4<f32>,
    cam_rot: mat4x4<f32>,
    params: vec4<f32>,
    prev_view_proj: mat4x4<f32>,
}

@group(0) @binding(0) var<uniform> cam: CameraUniform;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) color: vec4<f32>,
}

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) color: vec4<f32>,
}

@vertex
fn vs_main(in: VsIn) -> VsOut {
    var cp = cam.view_proj * vec4<f32>(in.pos, 1.0);
    // Tiny clip-space depth pull toward camera so surface quad-flow wireframes never z-fight!
    cp.z = cp.z - 0.00055 * cp.w;
    return VsOut(cp, in.color);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    return in.color;
}
