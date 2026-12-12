// Transition (QW-5): covers the pass's whole area, letterbox bars included, with a colour.
// ln_param(0u): x the shape (0 fade; 1 to 4 a wipe from the left, right, top or bottom; 5 an iris), y the coverage
// 0 to 1, zw the iris centre in virtual screen pixels.
// ln_param(1u): the colour, linear and premultiplied; its alpha scales the cover.
// Each pixel is placed on the 1280 by 720 virtual screen, centred and scaled to fit the area as the letterbox is,
// so the bars sit outside 0..1280 by 0..720 and are covered with the rest. For another game screen (E5) ln_param(2u)
// is its frame in the pass's pixels and ln_param(3u).xy its size, and pixels are placed through that frame.
fn post(i: LnPostIn) -> vec4<f32> {
    let p = ln_param(0u);
    let color = ln_param(1u);
    let src = ln_source_px(vec2<i32>(floor(i.px)));
    let res = ln_frame.resolution;
    let s = min(res.x / 1280.0, res.y / 720.0);
    let mid = vec2<f32>(640.0, 360.0);
    var v = (i.px - res * 0.5) / s + mid;
    var lo = mid - res * 0.5 / s;
    var hi = mid + res * 0.5 / s;
    // A game screen other than the landscape one (E5): row 2 is its frame in pass pixels, row 3 its size.
    let frame = ln_param(2u);
    let size = ln_param(3u).xy;
    if size.x > 0.0 {
        let k = size / frame.zw;
        v = (i.px - frame.xy) * k;
        lo = -frame.xy * k;
        hi = (res - frame.xy) * k;
    }
    let shape = u32(p.x + 0.5);
    let c = clamp(p.y, 0.0, 1.0);
    var w = 0.0;
    if shape == 0u {
        w = c;
    } else if shape == 1u {
        w = select(0.0, 1.0, v.x < lo.x + c * (hi.x - lo.x));
    } else if shape == 2u {
        w = select(0.0, 1.0, v.x > hi.x - c * (hi.x - lo.x));
    } else if shape == 3u {
        w = select(0.0, 1.0, v.y < lo.y + c * (hi.y - lo.y));
    } else if shape == 4u {
        w = select(0.0, 1.0, v.y > hi.y - c * (hi.y - lo.y));
    } else if c >= 1.0 {
        w = 1.0;
    } else {
        let far = max(abs(lo - p.zw), abs(hi - p.zw));
        let r = (1.0 - c) * length(far);
        w = clamp(length(v - p.zw) - r, 0.0, 1.0);
    }
    return src * (1.0 - w * color.a) + color * w;
}
