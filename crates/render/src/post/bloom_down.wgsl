// Bloom, downsampling: four bilinear taps one input texel diagonally from the centre of each output texel, so a
// level averages the input it covers. On the first level each tap keeps only the part of its colour above the
// threshold, measured on its brightest channel.
// ln_param(0u): x the threshold in linear light, 0 to 1; y the tap offset in output texels (one input texel);
// z 1 on the first level and 0 after it.
fn bloom_tap(uv: vec2<f32>, p: vec4<f32>) -> vec4<f32> {
    let c = ln_source(uv);
    let b = max(c.r, max(c.g, c.b));
    let kept = c * (max(b - p.x, 0.0) / max(b, 0.0001));
    return select(c, kept, p.z > 0.5);
}

fn post(i: LnPostIn) -> vec4<f32> {
    let p = ln_param(0u);
    let o = ln_frame.texel * p.y;
    let a = bloom_tap(i.uv - o, p) + bloom_tap(i.uv + vec2<f32>(o.x, -o.y), p);
    let b = bloom_tap(i.uv + vec2<f32>(-o.x, o.y), p) + bloom_tap(i.uv + o, p);
    return (a + b) * 0.25;
}
