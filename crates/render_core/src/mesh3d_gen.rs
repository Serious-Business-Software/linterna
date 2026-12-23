//! Procedural CCW greybox 3D primitive mesh generator.

use bytemuck::{Pod, Zeroable};
use game::d3::Primitive3d;
use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_2, PI, TAU};

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Vertex3d {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub tangent: [f32; 4],
}

#[derive(Clone, Debug)]
pub struct GeneratedMesh3d {
    pub vertices: Vec<Vertex3d>,
    pub indices: Vec<u16>,
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn vert(pos: [f32; 3], n: [f32; 3], uv: [f32; 2], hint: [f32; 3]) -> Vertex3d {
    let d = dot3(hint, n);
    let mut t = [hint[0] - n[0] * d, hint[1] - n[1] * d, hint[2] - n[2] * d];
    let mut len = dot3(t, t).sqrt();
    if len < 1e-5 {
        let fb = if n[1].abs() < 0.9 {
            [0.0, 1.0, 0.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        let d2 = dot3(fb, n);
        t = [fb[0] - n[0] * d2, fb[1] - n[1] * d2, fb[2] - n[2] * d2];
        len = dot3(t, t).sqrt();
    }
    let tangent = [t[0] / len, t[1] / len, t[2] / len, 1.0];
    Vertex3d {
        pos,
        normal: n,
        uv,
        tangent,
    }
}

#[derive(Default)]
struct Builder(Vec<Vertex3d>, Vec<u16>);

impl Builder {
    fn quad(&mut self, pts: [[f32; 3]; 4], n: [f32; 3], hint: [f32; 3]) {
        let b = self.0.len() as u16;
        for (p, uv) in pts
            .into_iter()
            .zip([[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]])
        {
            self.0.push(vert(p, n, uv, hint));
        }
        self.1
            .extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
    }

    fn tri(&mut self, pts: [Vertex3d; 3]) {
        let b = self.0.len() as u16;
        self.0.extend_from_slice(&pts);
        self.1.extend_from_slice(&[b, b + 1, b + 2]);
    }

    fn lat_rings(
        &mut self,
        y_off: f32,
        r: f32,
        t0: f32,
        t1: f32,
        stacks: usize,
        cap: (bool, bool),
    ) {
        let (slices, base) = (24usize, self.0.len() as u16);
        let row = (slices + 1) as u16;
        for i in 0..=stacks {
            let v = i as f32 / stacks as f32;
            let (st, ct) = (t0 + (t1 - t0) * v).sin_cos();
            for j in 0..=slices {
                let u = j as f32 / slices as f32;
                let (sp, cp) = (u * TAU).sin_cos();
                let n = [st * cp, ct, st * sp];
                self.0.push(vert(
                    [r * n[0], y_off + r * n[1], r * n[2]],
                    n,
                    [u, v],
                    [-sp, 0.0, cp],
                ));
            }
        }
        for i in 0..stacks {
            for j in 0..slices {
                let v00 = base + i as u16 * row + j as u16;
                let (v10, v01, v11) = (v00 + 1, v00 + row, v00 + row + 1);
                if !(cap.0 && i == 0) {
                    self.1.extend_from_slice(&[v00, v10, v11]);
                }
                if !(cap.1 && i + 1 == stacks) {
                    self.1.extend_from_slice(&[v00, v11, v01]);
                }
            }
        }
    }

    fn cyl_band(&mut self, r: f32, y_top: f32, y_bot: f32) {
        let (slices, base) = (24usize, self.0.len() as u16);
        let row = (slices + 1) as u16;
        for (i, y) in [y_top, y_bot].into_iter().enumerate() {
            for j in 0..=slices {
                let u = j as f32 / slices as f32;
                let (sp, cp) = (u * TAU).sin_cos();
                self.0.push(vert(
                    [r * cp, y, r * sp],
                    [cp, 0.0, sp],
                    [u, i as f32],
                    [-sp, 0.0, cp],
                ));
            }
        }
        for j in 0..slices as u16 {
            let (v00, v10, v01, v11) = (base + j, base + j + 1, base + row + j, base + row + j + 1);
            self.1.extend_from_slice(&[v00, v10, v11, v00, v11, v01]);
        }
    }

    fn cap(&mut self, y: f32, r: f32, up: bool) {
        let (slices, ny) = (24usize, if up { 1.0 } else { -1.0 });
        let n = [0.0, ny, 0.0];
        let center = self.0.len() as u16;
        self.0
            .push(vert([0.0, y, 0.0], n, [0.5, 0.5], [1.0, 0.0, 0.0]));
        let ring = self.0.len() as u16;
        for j in 0..slices {
            let (sp, cp) = ((j as f32 / slices as f32) * TAU).sin_cos();
            self.0.push(vert(
                [r * cp, y, r * sp],
                n,
                [0.5 + 0.5 * cp, 0.5 + 0.5 * sp],
                [1.0, 0.0, 0.0],
            ));
        }
        for j in 0..slices as u16 {
            let (a, b) = (ring + j, ring + (j + 1) % slices as u16);
            self.1
                .extend_from_slice(&if up { [center, b, a] } else { [center, a, b] });
        }
    }
}

/// Generates a unit-scale CCW outward-wound mesh centered at local origin.
pub fn generate_primitive_mesh(shape: Primitive3d) -> GeneratedMesh3d {
    let mut b = Builder::default();
    let h = 0.5f32;
    match shape {
        Primitive3d::Box => {
            let faces: [([f32; 3], [f32; 3], [f32; 3]); 6] = [
                ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
                ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
                ([1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]),
                ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
                ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
                ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            ];
            for (n, u, w) in faces {
                let pt = |su: f32, sw: f32| {
                    [
                        h * (n[0] + su * u[0] + sw * w[0]),
                        h * (n[1] + su * u[1] + sw * w[1]),
                        h * (n[2] + su * u[2] + sw * w[2]),
                    ]
                };
                b.quad(
                    [pt(-1.0, -1.0), pt(1.0, -1.0), pt(1.0, 1.0), pt(-1.0, 1.0)],
                    n,
                    u,
                );
            }
        }
        Primitive3d::Plane => b.quad(
            [[-h, 0.0, h], [h, 0.0, h], [h, 0.0, -h], [-h, 0.0, -h]],
            [0.0, 1.0, 0.0],
            [1.0, 0.0, 0.0],
        ),
        Primitive3d::Ramp => {
            b.quad(
                [[-h, -h, -h], [h, -h, -h], [h, -h, h], [-h, -h, h]],
                [0.0, -1.0, 0.0],
                [1.0, 0.0, 0.0],
            );
            b.quad(
                [[h, -h, -h], [-h, -h, -h], [-h, h, -h], [h, h, -h]],
                [0.0, 0.0, -1.0],
                [-1.0, 0.0, 0.0],
            );
            b.quad(
                [[-h, -h, h], [h, -h, h], [h, h, -h], [-h, h, -h]],
                [0.0, FRAC_1_SQRT_2, FRAC_1_SQRT_2],
                [1.0, 0.0, 0.0],
            );
            b.tri([
                vert([h, -h, h], [1.0, 0.0, 0.0], [0.0, 0.0], [0.0, 0.0, -1.0]),
                vert([h, -h, -h], [1.0, 0.0, 0.0], [1.0, 0.0], [0.0, 0.0, -1.0]),
                vert([h, h, -h], [1.0, 0.0, 0.0], [1.0, 1.0], [0.0, 0.0, -1.0]),
            ]);
            b.tri([
                vert([-h, -h, -h], [-1.0, 0.0, 0.0], [0.0, 0.0], [0.0, 0.0, 1.0]),
                vert([-h, -h, h], [-1.0, 0.0, 0.0], [1.0, 0.0], [0.0, 0.0, 1.0]),
                vert([-h, h, -h], [-1.0, 0.0, 0.0], [0.0, 1.0], [0.0, 0.0, 1.0]),
            ]);
        }
        Primitive3d::Sphere => b.lat_rings(0.0, h, 0.0, PI, 16, (true, true)),
        Primitive3d::Capsule {
            half_height,
            radius,
        } => {
            let hh = (half_height.0 as f32 / 65536.0).max(0.0);
            let r = (radius.0 as f32 / 65536.0).max(1e-3);
            b.lat_rings(hh, r, 0.0, FRAC_PI_2, 8, (true, false));
            if hh > 1e-5 {
                b.cyl_band(r, hh, -hh);
            }
            b.lat_rings(-hh, r, FRAC_PI_2, PI, 8, (false, true));
        }
        Primitive3d::Cylinder => {
            b.cyl_band(h, h, -h);
            b.cap(h, h, true);
            b.cap(-h, h, false);
        }
        Primitive3d::Cone => {
            let inv = 1.0 / 1.25f32.sqrt();
            let (nr, ny) = (1.0 * inv, 0.5 * inv);
            for j in 0..24 {
                let (p0, p1) = (j as f32 / 24.0 * TAU, (j + 1) as f32 / 24.0 * TAU);
                let ((s0, c0), (s1, c1), (sm, cm)) =
                    (p0.sin_cos(), p1.sin_cos(), (0.5 * (p0 + p1)).sin_cos());
                b.tri([
                    vert(
                        [0.0, h, 0.0],
                        [nr * cm, ny, nr * sm],
                        [0.5, 0.0],
                        [-sm, 0.0, cm],
                    ),
                    vert(
                        [h * c1, -h, h * s1],
                        [nr * c1, ny, nr * s1],
                        [(j + 1) as f32 / 24.0, 1.0],
                        [-s1, 0.0, c1],
                    ),
                    vert(
                        [h * c0, -h, h * s0],
                        [nr * c0, ny, nr * s0],
                        [j as f32 / 24.0, 1.0],
                        [-s0, 0.0, c0],
                    ),
                ]);
            }
            b.cap(-h, h, false);
        }
    }
    GeneratedMesh3d {
        vertices: b.0,
        indices: b.1,
    }
}
