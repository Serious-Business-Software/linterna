use app::gfx::canvas_formats;
use wgpu::TextureFormat as F;

#[test]
fn an_srgb_surface_format_is_used_directly() {
    let (surface, view) = canvas_formats(&[F::Bgra8Unorm, F::Bgra8UnormSrgb], F::Bgra8Unorm);
    assert_eq!((surface, view), (F::Bgra8UnormSrgb, None));
}

#[test]
fn a_linear_only_canvas_is_drawn_through_an_srgb_view() {
    // What WebGPU offers for a canvas: no sRGB surface format, but an sRGB view of the linear one.
    let formats = [F::Bgra8Unorm, F::Rgba8Unorm, F::Rgba16Float];
    let (surface, view) = canvas_formats(&formats, F::Bgra8Unorm);
    assert_eq!((surface, view), (F::Bgra8Unorm, Some(F::Bgra8UnormSrgb)));
    let (surface, view) = canvas_formats(&formats, F::Rgba8Unorm);
    assert_eq!((surface, view), (F::Rgba8Unorm, Some(F::Rgba8UnormSrgb)));
}

#[test]
fn a_format_without_an_srgb_twin_is_kept_as_it_is() {
    assert_eq!(
        canvas_formats(&[F::Rgba16Float], F::Rgba16Float),
        (F::Rgba16Float, None)
    );
}
