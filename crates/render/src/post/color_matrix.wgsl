// Colour matrix: each colour times a 3 by 3 matrix plus an offset scaled by its alpha, in linear light, clamped at
// 0. Alpha is kept. The colour vision filters (protanopia and the rest) are all this one pass.
// ln_param(0u) to ln_param(2u): the matrix rows for red, green and blue; x, y and z multiply red, green and blue,
// and w is the offset.
fn post(i: LnPostIn) -> vec4<f32> {
    let src = ln_source_px(vec2<i32>(floor(i.px)));
    let r = dot(ln_param(0u), src);
    let g = dot(ln_param(1u), src);
    let b = dot(ln_param(2u), src);
    return vec4<f32>(max(vec3<f32>(r, g, b), vec3<f32>(0.0)), src.a);
}
