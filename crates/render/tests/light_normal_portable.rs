//! CL contract test 14 for the light shaders (rule 16): the lights that shade normal-mapped items pass the portable
//! (WebGL2) profile through `render::shader::portable_violations`.

use render::normals::LIGHT_NORMAL_WGSL;
use render::shader::portable_violations;

#[test]
fn the_shaded_light_shader_is_portable() {
    let found = portable_violations(LIGHT_NORMAL_WGSL);
    assert!(found.is_empty(), "{found:?}");
    for entry in ["fn vs(", "fn fs(", "fn fs_shadowed("] {
        assert!(LIGHT_NORMAL_WGSL.contains(entry), "{entry}");
    }
}
