struct ShadowEnv { skip: array<vec4<f32>, 41>, shadow_vp: mat4x4<f32> }
struct DrawUniform { model: mat4x4<f32> }
@group(0) @binding(1) var<uniform> env: ShadowEnv;
@group(1) @binding(0) var<uniform> draw: DrawUniform;
@vertex
fn vs_main(@location(0) pos: vec3<f32>) -> @builtin(position) vec4<f32> {
    return env.shadow_vp * (draw.model * vec4<f32>(pos, 1.0));
}
