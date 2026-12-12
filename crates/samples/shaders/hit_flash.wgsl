// Juice lab's hit flash: turns a shape white by its item's first custom value, 1 on the tick of the hit and fading
// to 0. Colours are premultiplied, so white at this pixel's coverage is the coverage itself.
fn material(i: LnMaterialIn) -> vec4<f32> {
    let colour = ln_sprite(i);
    let flash = clamp(i.custom.x, 0.0, 1.0);
    return vec4<f32>(mix(colour.rgb, vec3<f32>(colour.a), flash), colour.a);
}
