// Vignette: blends towards a colour away from the centre of the pass's area.
// ln_param(0u): x the strength, 0 to 255; y the radius, 0 to 2, the distance from the centre (1 at the edges'
// midpoints) where the blend starts; it reaches full strength 0.5 further out.
// ln_param(1u): the colour, linear and premultiplied; its alpha scales the blend.
fn post(i: LnPostIn) -> vec4<f32> {
    let p = ln_param(0u);
    let color = ln_param(1u);
    let src = ln_source_px(vec2<i32>(floor(i.px)));
    let d = length(i.uv - vec2<f32>(0.5)) * 2.0;
    let t = clamp((d - p.y) * 2.0, 0.0, 1.0);
    let w = p.x / 255.0 * t * t * (3.0 - 2.0 * t);
    return src * (1.0 - w * color.a) + color * w;
}
