//! The passes that find the light between near surfaces run on every device.

use render::d3::lit::near_light_wgsl;

#[test]
fn the_passes_run_on_webgl2() {
    let text = near_light_wgsl();
    let found = render::shader::portable_violations(&text);
    assert!(found.is_empty(), "{found:?}");
    for entry in ["fn vs_whole(", "fn fs_gather(", "fn fs_smooth("] {
        assert_eq!(text.matches(entry).count(), 1, "{entry}");
    }
}

#[test]
fn nothing_is_kept_from_picture_to_picture() {
    let text = near_light_wgsl();
    // The camera, the lights and two textures are all that the passes could read: no clock, no count of frames.
    assert!(!text.contains("textureSample") && !text.contains("var<uniform>"));
    assert_eq!(text.matches("@group(").count(), 2);
}

#[test]
fn numbers_are_packed_without_the_functions_that_metal_gets_wrong() {
    let text = near_light_wgsl();
    let calls = text.lines().filter(|l| !l.starts_with("//"));
    let wrong: Vec<&str> = calls.filter(|l| l.contains("pack2x16")).collect();
    assert!(wrong.is_empty(), "{wrong:?}");
}
