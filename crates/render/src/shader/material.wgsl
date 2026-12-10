struct LnMaterialIn {
    uv: vec2<f32>,
    source_uv: vec2<f32>,
    tint: vec4<f32>,
    custom: vec4<f32>,
    frag_px: vec2<f32>,
};
@group(0) @binding(1) var ln_source_tex: texture_2d<f32>;
@group(0) @binding(2) var ln_source_smp: sampler;
// Engine-private, set per draw: the drawn area's top left in pixels, then 1 in `z` when the source already holds
// premultiplied colour (a render target).
@group(0) @binding(3) var<uniform> ln_draw: vec4<f32>;

// The item's own colour, premultiplied and multiplied by its tint, as the plain sprite shader draws it.
fn ln_sprite_at(i: LnMaterialIn, source_uv: vec2<f32>) -> vec4<f32> {
    let c = textureSampleLevel(ln_source_tex, ln_source_smp, source_uv, 0.0);
    return vec4<f32>(c.rgb * mix(c.a, 1.0, ln_draw.z), c.a) * i.tint;
}

fn ln_sprite(i: LnMaterialIn) -> vec4<f32> {
    return ln_sprite_at(i, i.source_uv);
}

struct LnMaterialVary {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) source_uv: vec2<f32>,
    @location(2) tint: vec4<f32>,
    @location(3) custom: vec4<f32>,
};

// The checking entry points: a quad over the whole area. The item families' own vertex stages replace this one.
@vertex
fn ln_material_vs(@builtin(vertex_index) vi: u32) -> LnMaterialVary {
    let corner = vec2<f32>(f32(vi & 1u), f32((vi >> 1u) & 1u));
    var o: LnMaterialVary;
    o.pos = vec4<f32>(corner.x * 2.0 - 1.0, 1.0 - corner.y * 2.0, 0.0, 1.0);
    o.uv = corner;
    o.source_uv = corner;
    o.tint = vec4<f32>(1.0);
    o.custom = vec4<f32>(0.0);
    return o;
}

@fragment
fn ln_material_fs(v: LnMaterialVary) -> @location(0) vec4<f32> {
    return material(LnMaterialIn(v.uv, v.source_uv, v.tint, v.custom, v.pos.xy));
}
