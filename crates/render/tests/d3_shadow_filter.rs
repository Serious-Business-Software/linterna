use game::d3::DrawList3d;

#[test]
fn directional_shadow_filter_is_local_to_the_frame() {
    let mut list = DrawList3d::new();
    assert_eq!(list.shadow_radius_texels(), 0);
    list.set_shadow_radius_texels(9);
    assert_eq!(list.shadow_radius_texels(), 9);
    assert_ne!(list, DrawList3d::default());
    assert!(!list.is_empty());
    let copy = list.clone();
    list.set_shadow_radius_texels(u8::MAX);
    assert_eq!(list.shadow_radius_texels(), 16);
    assert_eq!(copy.shadow_radius_texels(), 9);
    list.clear();
    assert_eq!(list, DrawList3d::EMPTY);
    assert_eq!(list.shadow_radius_texels(), 0);
}
