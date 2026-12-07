// LUT: maps each colour through a 16 by 16 by 16 colour cube, indexed by the sRGB-encoded colour as an image
// editor would. Texture slot 0 holds the cube as a 256 by 16 strip of sixteen 16 by 16 slices: blue picks the
// slice, red the column within it and green the row. Red and green are filtered by the sampler, blue between two
// slices here. Alpha is kept.
// ln_param(0u).x: the strength, 0 to 255.
fn lut_encode(v: f32) -> f32 {
    let c = clamp(v, 0.0, 1.0);
    return select(1.055 * pow(c, 1.0 / 2.4) - 0.055, c * 12.92, c <= 0.0031308);
}

fn lut_at(slice: f32, r: f32, g: f32) -> vec4<f32> {
    return ln_extra0(vec2<f32>((slice * 16.0 + r * 15.0 + 0.5) / 256.0, (g * 15.0 + 0.5) / 16.0));
}

fn post(i: LnPostIn) -> vec4<f32> {
    let src = ln_source_px(vec2<i32>(floor(i.px)));
    let r = lut_encode(src.r);
    let g = lut_encode(src.g);
    let b = lut_encode(src.b) * 15.0;
    let lo = floor(b);
    let graded = mix(lut_at(lo, r, g), lut_at(min(lo + 1.0, 15.0), r, g), b - lo);
    return vec4<f32>(mix(src.rgb, graded.rgb, ln_param(0u).x / 255.0), src.a);
}
