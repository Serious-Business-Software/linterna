//! CL contract test 14: the normal pass shader passes the portable (WebGL2) profile of rule 16, checked through the
//! public helper `render::shader::portable_violations`, which refuses what WebGL2 cannot run.

use render::normals::NORMAL_ATLAS_WGSL;
use render::shader::portable_violations;

const QUAD: &str = "struct VOut {\n    @builtin(position) pos: vec4<f32>,\n    LOCATIONS};\n\
    @vertex\nfn vs() -> VOut {\n    var o: VOut;\n    o.pos = vec4(0.0);\n    return o;\n}\n\
    @fragment\nfn fs(i: VOut) -> @location(0) vec4<f32> {\n    return BODY;\n}\n";

/// A vertex and fragment pair passing `n` flat locations, whose fragment returns `body`.
fn module(n: u32, body: &str) -> String {
    let locations: String = (0..n)
        .map(|k| format!("@location({k}) @interpolate(flat) v{k}: u32,\n    "))
        .collect();
    QUAD.replace("LOCATIONS", &locations).replace("BODY", body)
}

#[test]
fn the_normal_pass_shader_is_portable() {
    let found = portable_violations(NORMAL_ATLAS_WGSL);
    assert!(found.is_empty(), "{found:?}");
    for entry in ["fn vs(", "fn vs_transformed(", "fn fs("] {
        assert!(NORMAL_ATLAS_WGSL.contains(entry), "{entry}");
    }
}

#[test]
fn a_plain_module_has_no_violations() {
    assert_eq!(
        portable_violations(&module(8, "vec4(0.0)")),
        Vec::<String>::new()
    );
}

#[test]
fn denied_built_ins_are_each_named() {
    let found = portable_violations(&module(
        1,
        "unpack4x8unorm(i.v0) + vec4(f32(countOneBits(i.v0)))",
    ));
    assert!(
        found.iter().any(|m| m.contains("`unpack4x8unorm`")),
        "{found:?}"
    );
    assert!(
        found.iter().any(|m| m.contains("`countOneBits`")),
        "{found:?}"
    );
    let layers = "@group(0) @binding(0) var t: texture_2d_array<f32>;\n";
    let source = format!("{layers}{}", module(1, "vec4(f32(textureNumLayers(t)))"));
    let found = portable_violations(&source);
    assert!(
        found.iter().any(|m| m.contains("`textureNumLayers`")),
        "{found:?}"
    );
}

#[test]
fn more_than_eight_locations_and_bad_source_are_refused() {
    let found = portable_violations(&module(9, "vec4(0.0)"));
    assert!(
        found.iter().any(|m| m.contains("9 inter-stage locations")),
        "{found:?}"
    );
    assert_eq!(portable_violations("fn broken( {").len(), 1);
}
