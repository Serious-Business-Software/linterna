// Bloom, upsampling: a 3 by 3 tent filter over the coarser level (the input), one output texel apart, mixed with
// this level's downsampled image (texture slot 0) by the radius, so a larger radius gives the coarser levels more
// of the glow.
// ln_param(0u).x: the radius, 0 to 255.
fn post(i: LnPostIn) -> vec4<f32> {
    let o = ln_frame.texel;
    let x = vec2<f32>(o.x, 0.0);
    let y = vec2<f32>(0.0, o.y);
    let corners = (ln_source(i.uv - o) + ln_source(i.uv + o)) + (ln_source(i.uv + x - y) + ln_source(i.uv - x + y));
    let sides = (ln_source(i.uv - x) + ln_source(i.uv + x)) + (ln_source(i.uv - y) + ln_source(i.uv + y));
    let tent = (corners + sides * 2.0 + ln_source(i.uv) * 4.0) / 16.0;
    return mix(ln_extra0(i.uv), tent, ln_param(0u).x / 255.0);
}
