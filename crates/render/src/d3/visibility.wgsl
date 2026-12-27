fn shadow_vis(wp: vec3<f32>, n: vec3<f32>, dl: vec3<f32>) -> f32 {
    let nb = n * (env.shadow_params.z * (1.25 - max(dot(n, dl), 0.0)));
    let sc = env.shadow_vp * vec4<f32>(wp + nb, 1.0);
    let suv = vec2<f32>(sc.x * 0.5 + 0.5, 0.5 - sc.y * 0.5);
    let d = sc.z / sc.w;
    if (env.shadow_params.w > 0.0) {
        return soft_visibility(suv, d, n, dl);
    }
    let ts = env.shadow_params.y * 0.5;
    let pcf = 0.25 * (
        textureSampleCompare(shadow_tex, shadow_samp, suv + vec2<f32>(-ts, -ts), d)
        + textureSampleCompare(shadow_tex, shadow_samp, suv + vec2<f32>(ts, -ts), d)
        + textureSampleCompare(shadow_tex, shadow_samp, suv + vec2<f32>(-ts, ts), d)
        + textureSampleCompare(shadow_tex, shadow_samp, suv + vec2<f32>(ts, ts), d)
    );
    let oob = suv.x <= 0.0 || suv.x >= 1.0 || suv.y <= 0.0 || suv.y >= 1.0 || d <= 0.0 || d >= 1.0;
    return select(select(1.0, pcf, env.shadow_params.x > 0.5), 1.0, oob);
}

// A fixed golden-angle disc avoids a screen-space noise pattern. Adjust the
// depth at each tap for the tangent plane of the receiver. The orthographic
// shadow matrix rows are the light axes scaled by their projection factors.
fn soft_visibility(uv: vec2<f32>, depth: f32, n: vec3<f32>, dl: vec3<f32>) -> f32 {
    let rows = transpose(env.shadow_vp);
    let x = rows[0].xyz;
    let y = rows[1].xyz;
    let normal_xy = vec2<f32>(dot(n,x)/dot(x,x), -dot(n,y)/dot(y,y));
    let gradient = 2.0 * length(rows[2].xyz) * normal_xy / max(dot(n,dl), 0.2);
    let radius = env.shadow_params.y * env.shadow_params.w;
    var axis = vec2<f32>(1.0, 0.0);
    var total = 0.0;
    for (var i = 0u; i < 32u; i++) {
        let r2 = (f32(i) + 0.5) / 32.0;
        let delta = axis * (sqrt(r2) * radius);
        let tap = uv + delta;
        let z = depth + dot(gradient, delta);
        let vis = textureSampleCompareLevel(shadow_tex, shadow_samp, tap, z);
        let outside = any(tap < vec2<f32>(0.0)) || any(tap > vec2<f32>(1.0)) || z <= 0.0 || z >= 1.0;
        total += (1.0 - r2) * select(vis, 1.0, outside);
        axis = -0.73736888 * axis + 0.67549029 * vec2<f32>(-axis.y, axis.x);
    }
    return total / 16.0;
}
