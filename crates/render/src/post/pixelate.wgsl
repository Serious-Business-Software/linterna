// Pixelate: square blocks anchored at the area's top left, each showing the input texel at its centre.
// ln_param(0u).x: the block side in virtual pixels, 1 to 64; rounded to whole output pixels, at least 1.
fn post(i: LnPostIn) -> vec4<f32> {
    let cell = max(1, i32(round(ln_param(0u).x * ln_frame.virtual_px)));
    let p = vec2<i32>(floor(i.px));
    return ln_source_px(p / cell * cell + cell / 2);
}
