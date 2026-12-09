//! The window device asks only for limits the adapter offers (F-140). The iOS simulator's Metal adapter offers 15
//! inter-stage shader variables where `wgpu::Limits::default()` asks for 16, so a fixed default request fails there.

use runtime::gfx::device_limits;

#[test]
fn a_full_adapter_gets_the_default_limits() {
    assert_eq!(
        device_limits(&wgpu::Limits::default()),
        wgpu::Limits::default()
    );
}

#[test]
fn a_smaller_adapter_gets_limits_it_can_meet() {
    let offered = wgpu::Limits {
        max_inter_stage_shader_variables: 15,
        max_texture_dimension_2d: 16384,
        ..wgpu::Limits::default()
    };
    let asked = device_limits(&offered);
    assert!(asked.check_limits(&offered));
    assert_eq!(asked.max_inter_stage_shader_variables, 15);
    assert_eq!(
        asked.max_texture_dimension_2d, 16384,
        "the adapter's texture size is kept, so large atlases still fit"
    );
}

#[test]
fn a_better_adapter_still_gets_the_defaults() {
    let offered = wgpu::Limits {
        max_bind_groups: 8,
        ..wgpu::Limits::default()
    };
    assert_eq!(device_limits(&offered), wgpu::Limits::default());
}
