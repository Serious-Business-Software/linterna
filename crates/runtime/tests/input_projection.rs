//! Scripted registrations for quantization and projection.

#[allow(dead_code)]
mod input_fixture;
mod input_projection_cases;
#[allow(dead_code)]
mod input_resolver;

use input_fixture::fixture;
use input_projection_cases::{mouse_cases, quantization_cases};

#[test]
fn quantization_has_fixed_boundaries() {
    quantization_cases(&mut fixture());
}

#[test]
fn mouse_uses_tick_camera_and_shell_letterbox() {
    mouse_cases(&mut fixture());
}
