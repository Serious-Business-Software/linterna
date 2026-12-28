// Two passes over a survey (see near.wgsl). The first looks from each pixel along a few lines across the picture for
// surfaces that rise above its own. They close part of the sky and hand on the light that leaves them. The second smooths
// what is found, within each surface.
@vertex
fn vs_whole(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u)) * 2.0 - 1.0, 0.0, 1.0);
}
// The share of a slice's light that arrives between the eye and angle `h`, on a surface whose normal is at angle `n` in it.
fn share_to(h: f32, n: f32) -> f32 {
    return 0.25 * (cos(n) + 2.0 * h * sin(n) - cos(2.0 * h - n));
}
@fragment
fn fs_gather(@builtin(position) pixel: vec4<f32>) -> @location(0) vec4<u32> {
    let setting = near_setting(1u);
    let size = setting.xy;
    let reach = setting.w;
    let lens = near_setting(3u);
    let count = near_setting(2u).zw;
    let middle = floor(pixel.xy) + 0.5;
    var here = load_near(middle, size);
    if (here.depth == 0.0) { return vec4<u32>(0u); }
    let place = place_near(middle, here.depth, size, lens);
    let eye = select(vec3<f32>(0.0, 0.0, 1.0), normalize(-place), lens.z > 0.5);
    let ahead = select(1.0, here.depth, lens.z > 0.5);
    let radius = min(reach * size.y / (2.0 * lens.y * ahead), size.y * 0.3);
    // Neighbours look along other lines and at other distances, in a pattern of 4 by 4 pixels that starts at the corner of
    // the camera's own picture. The second pass takes the mean of one whole pattern.
    let cell = vec2<u32>(pixel.xy) & vec2<u32>(3u);
    let turn = f32((((cell.x + cell.y) & 3u) << 2u) + cell.x) / 16.0;
    let start = (f32((cell.y + 4u - cell.x) & 3u) + 0.5) / 4.0;
    var light = vec3<f32>(0.0);
    var open = 0.0;
    var whole = 0.0;
    for (var slice = 0.0; slice < count.x; slice = slice + 1.0) {
        let turned = (slice + turn) * 3.14159265 / count.x;
        let across = vec3<f32>(cos(turned), sin(turned), 0.0);
        let along = normalize(across - eye * dot(across, eye));
        let axis = cross(along, eye);
        let flat_n = here.n - axis * dot(here.n, axis);
        let weight = length(flat_n);
        if (weight < 1e-3) { continue; }
        let lean = acos(clamp(dot(flat_n, eye) / weight, -1.0, 1.0));
        let n = select(-lean, lean, dot(flat_n, along) >= 0.0);
        for (var side = -1.0; side < 2.0; side = side + 2.0) {
            let sky = n + side * 1.5707963;
            var horizon = sky;
            whole = whole + weight * share_to(sky, n);
            for (var i = 0.0; i < count.y; i = i + 1.0) {
                let far = (i + start) / count.y;
                let by = across.xy * vec2<f32>(side, -side) * (1.0 + far * far * radius);
                let there = floor(middle + by) + 0.5;
                if (any(there < vec2<f32>(0.0)) || any(there > size)) { break; }
                let it = load_near(there, size);
                if (it.depth == 0.0) { continue; }
                let to = place_near(there, it.depth, size, lens) - place;
                let d = max(length(to), 1e-6);
                let fade = clamp(2.0 - 2.0 * d / reach, 0.0, 1.0);
                // A little lower than it is, since a flat surface is not quite flat in whole pixels.
                let seen = acos(clamp(dot(to, eye) / d, -1.0, 1.0)) + 0.05;
                let above = mix(side * sky, min(seen, side * sky), fade);
                if (above >= side * horizon) { continue; }
                let closed = weight * (share_to(horizon, n) - share_to(side * above, n));
                horizon = side * above;
                light = light + it.light * (closed * faces(dot(it.n, to)));
            }
            open = open + weight * share_to(horizon, n);
        }
    }
    let all = max(whole, 1e-4);
    here.light = light / all;
    here.open = clamp(open / all, 0.0, 1.0);
    return pack_near(here);
}
// 1 for a surface that faces the pixel that looks at it. The back of one hands on nothing.
fn faces(facing: f32) -> f32 {
    return select(0.0, 1.0, facing < 0.0);
}
@fragment
fn fs_smooth(@builtin(position) pixel: vec4<f32>) -> @location(0) vec4<u32> {
    let setting = near_setting(1u);
    let size = setting.xy;
    let lens = near_setting(3u);
    let middle = floor(pixel.xy) + 0.5;
    var here = load_near(middle, size);
    if (here.depth == 0.0) { return vec4<u32>(0u); }
    let place = place_near(middle, here.depth, size, lens);
    let wide = 2.0 * lens.y / size.y * select(1.0, here.depth, lens.z > 0.5);
    let slack = 2.0 * wide + 0.02 * setting.w;
    var sum = vec4<f32>(here.light, here.open);
    var total = 1.0;
    for (var y = -2.0; y < 2.5; y = y + 1.0) {
        for (var x = -2.0; x < 2.5; x = x + 1.0) {
            let there = middle + vec2<f32>(x, y);
            if ((x == 0.0 && y == 0.0) || any(there < vec2<f32>(0.0)) || any(there > size)) { continue; }
            let it = load_near(there, size);
            if (it.depth == 0.0) { continue; }
            let off = dot(here.n, place_near(there, it.depth, size, lens) - place);
            let same = max(1.0 - abs(off) / slack, 0.0) * smoothstep(0.5, 0.9, dot(here.n, it.n));
            // Half at the edges, so that five pixels hold one pattern of four.
            let weight = same * select(1.0, 0.5, abs(x) > 1.5) * select(1.0, 0.5, abs(y) > 1.5);
            sum = sum + vec4<f32>(it.light, it.open) * weight;
            total = total + weight;
        }
    }
    here.light = sum.rgb / total;
    here.open = sum.a / total;
    return pack_near(here);
}
