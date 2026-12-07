// Chromatic aberration: red sampled outwards and blue inwards, by nothing at the centre of the pass's area and
// by the offset at the edges' midpoints.
// ln_param(0u).x: the offset in virtual pixels, -16 to 16; a negative offset swaps the directions.
fn post(i: LnPostIn) -> vec4<f32> {
    let shift = (i.uv - vec2<f32>(0.5)) * 2.0 * ln_param(0u).x * ln_frame.virtual_px * ln_frame.texel;
    let src = ln_source_px(vec2<i32>(floor(i.px)));
    let r = ln_source(i.uv + shift).r;
    let b = ln_source(i.uv - shift).b;
    return vec4<f32>(r, src.g, b, src.a);
}
