// Grade: exposure, then contrast around mid grey, then saturation around the Rec. 709 luma, then a tint, all in
// linear light. Alpha is kept.
// ln_param(0u): x the exposure in stops, -8 to 8; y the contrast, 0 to 4; z the saturation, 0 to 4.
// ln_param(1u): the tint, linear and premultiplied; the colour is multiplied by 1 - alpha + tint.
fn post(i: LnPostIn) -> vec4<f32> {
    let p = ln_param(0u);
    let tint = ln_param(1u);
    let src = ln_source_px(vec2<i32>(floor(i.px)));
    var c = src.rgb * exp2(p.x);
    c = max((c - vec3<f32>(0.18)) * p.y + vec3<f32>(0.18), vec3<f32>(0.0));
    let luma = c.r * 0.2126 + c.g * 0.7152 + c.b * 0.0722;
    c = max(vec3<f32>(luma) + (c - vec3<f32>(luma)) * p.z, vec3<f32>(0.0));
    c = c * (vec3<f32>(1.0 - tint.a) + tint.rgb);
    return vec4<f32>(c, src.a);
}
