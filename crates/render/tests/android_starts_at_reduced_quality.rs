//! Render contract Fixed rule 16 on Android (AN-2): a device reporting the `android` OS starts at the `Reduced`
//! quality tier, like iOS, whichever backend it uses.

use game::render::Quality;
use render::compose::backend_kind;
use render::plan::{DeviceCaps, default_quality};

fn caps(backend: wgpu::Backend) -> DeviceCaps {
    DeviceCaps {
        max_texture_side: 8192,
        float_render: true,
        backend: backend_kind(backend),
    }
}

#[test]
fn android_starts_reduced_on_vulkan_and_gl() {
    for backend in [wgpu::Backend::Vulkan, wgpu::Backend::Gl] {
        assert_eq!(
            default_quality(&caps(backend), "android"),
            Quality::Reduced,
            "{backend:?} on android"
        );
    }
}
