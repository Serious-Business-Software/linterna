// CRT: barrel distortion, a dark scanline every three virtual pixels of the bent picture, and an aperture mask of
// red, green and blue stripes one virtual pixel wide (rounded to whole output pixels, at least 1). Outside the
// bent picture is opaque black.
// ln_param(0u): x the curvature, 0 to 1; y the scanline strength, 0 to 255; z the mask strength, 0 to 255.
fn post(i: LnPostIn) -> vec4<f32> {
    let p = ln_param(0u);
    let q = i.uv * 2.0 - vec2<f32>(1.0);
    let bent = q * (1.0 + p.x * 0.25 * dot(q, q));
    if abs(bent.x) > 1.0 || abs(bent.y) > 1.0 {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let uv = bent * 0.5 + vec2<f32>(0.5);
    let c = ln_source(uv);
    let line = uv.y * ln_frame.resolution.y / ln_frame.virtual_px;
    let scan = 0.5 + 0.5 * cos(line * 2.0943951);
    let dim = 1.0 - p.y / 255.0 * (1.0 - scan);
    let stripe = max(1, i32(round(ln_frame.virtual_px)));
    let column = i32(floor(i.px.x)) / stripe % 3;
    let w = select(vec3<f32>(1.0 - p.z / 255.0), vec3<f32>(1.0), vec3<i32>(0, 1, 2) == vec3<i32>(column));
    return vec4<f32>(c.rgb * dim * w, c.a);
}
