use crate::render::Viewport;
use fixed::{Angle, Fx, QuatFx, Ray3, Sat, Vec3Fx, WorldPos, WorldPos3};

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

    pub fn view_plane_ray(&self, plane_pos: WorldPos, max_dist: Fx) -> Option<(WorldPos3, Ray3)> {
        if max_dist.0 < 0 {
            return None;
        }
        let plane_xy = WorldPos::default().delta_to(plane_pos);
        match self.projection {
            Projection3d::Perspective { fov_y, .. } => {
                if fov_y.0 == 0 || fov_y.0 >= Angle::HALF_TURN.0 {
                    return None;
                }
                let (s, c) = Angle(fov_y.0 >> 1).sin_cos();
                if s.0 <= 0 || c.0 <= 0 {
                    return None;
                }
                let tan = ((i128::from(s.0) << 16) + i128::from(c.0) / 2) / i128::from(c.0);
                let mut sat = Sat::default();
                let local_dir = Vec3Fx::new(
                    sat.narrow_wide((i128::from(plane_xy.x.0) * tan) >> 16),
                    sat.narrow_wide((i128::from(plane_xy.y.0) * tan) >> 16),
                    Fx::ONE.neg(),
                );
                let ray = Ray3::new(Vec3Fx::ZERO, self.orientation.rotate(local_dir), max_dist)?;
                Some((self.eye, ray))
            }
            Projection3d::Orthographic { half_height, .. } => {
                if half_height.0 <= 0 {
                    return None;
                }
                let local_off = Vec3Fx::new(
                    plane_xy.x.mul_sat(half_height),
                    plane_xy.y.mul_sat(half_height),
                    Fx::ZERO,
                );
                let origin = self.eye.offset(self.orientation.rotate(local_off));
                let ray = Ray3::new(
                    Vec3Fx::ZERO,
                    self.orientation.rotate(Vec3Fx::NEG_Z),
                    max_dist,
                )?;
                Some((origin, ray))
            }
        }
    }
}
