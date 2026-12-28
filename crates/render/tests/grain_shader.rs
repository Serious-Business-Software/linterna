use render::granular::shader;
#[test]
fn splat_pass_compiles_without_a_rig() {
    let src = shader(None);
    let module = naga::front::wgsl::parse_str(&src).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .unwrap();
    assert_eq!(module.entry_points.len(), 6);
}
