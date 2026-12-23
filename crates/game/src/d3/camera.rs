use crate::render::Viewport;
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Projection3d {
    Perspective { fov_y: Angle, near: Fx, far: Fx },
    Orthographic { half_height: Fx, near: Fx, far: Fx },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Camera3d {
    pub eye: WorldPos3,
    pub orientation: QuatFx,
    pub projection: Projection3d,
    pub viewport: Viewport,
}
impl Camera3d {
    pub fn look_at(eye: WorldPos3, target: WorldPos3, up: Vec3Fx, proj: Projection3d) -> Self {
        Camera3d {
            eye,
            orientation: QuatFx::look_rotation(eye.delta_to(target), up),
            projection: proj,
            viewport: Viewport::FULL,
        }
    }
}
