use port::{CanvasRenderer, Renderer, soft::SoftCanvas};

#[test]
fn canvas_renderer_reports_no_3d_or_shadow_maps() {
    let soft = CanvasRenderer::new(SoftCanvas::new());
    let f = soft.features();
    assert!(!f.d3);
    assert!(!f.shadow_maps_3d);
}
