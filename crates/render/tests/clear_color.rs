use game::Color;
use render::gpu::Gpu;
use render::pipeline::{
    CLEAR_COLOR, OFFSCREEN_FORMAT, SpriteRenderer, clear_color, render_offscreen,
    render_offscreen_clear,
};
use render::present::Camera;

#[test]
fn no_background_keeps_the_slate_and_a_colour_gives_its_linear_value() {
    assert_eq!(clear_color(None), CLEAR_COLOR);
    let black = clear_color(Some(Color::Black));
    assert!(black[..3].iter().all(|&c| c > 0.0 && c < 0.01), "{black:?}");
    assert_eq!(black[3], 1.0);
}

#[test]
fn an_offscreen_frame_is_cleared_to_the_chosen_background() {
    let gpu = Gpu::new_headless().unwrap();
    let mut r = SpriteRenderer::new(&gpu, OFFSCREEN_FORMAT);
    let camera = Camera {
        center: fixed::WorldPos::default(),
        half_extent_units: [8.0, 8.0],
    };
    let slate = render_offscreen(&gpu, &mut r, [16, 16], &camera, &[]).unwrap();
    let same = render_offscreen_clear(&gpu, &mut r, [16, 16], &camera, &[], CLEAR_COLOR).unwrap();
    assert_eq!(slate.pixels, same.pixels);
    let black = clear_color(Some(Color::Black));
    let dark = render_offscreen_clear(&gpu, &mut r, [16, 16], &camera, &[], black).unwrap();
    let p = dark.pixel(3, 3);
    assert!(p[0] <= 12 && p[1] <= 12 && p[2] <= 14, "{p:?}");
    assert!(slate.pixel(3, 3)[0] > 40);
}
