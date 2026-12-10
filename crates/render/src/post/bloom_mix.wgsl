// Bloom, the last step: the input plus the glow (texture slot 0, the largest upsampled level) times the
// intensity. Alpha is kept.
// ln_param(0u).x: the intensity, 0 to 4.
fn post(i: LnPostIn) -> vec4<f32> {
    let src = ln_source_px(vec2<i32>(floor(i.px)));
    return vec4<f32>(src.rgb + ln_extra0(i.uv).rgb * ln_param(0u).x, src.a);
}
