//! A box may be left out only when no point in it can be drawn, however it is turned, slanted, posed or rounded.

use render_core::view3d::{Box3, ClipView, PosedBounds, ShadowView};

type Matrix = [[f32; 4]; 4];

/// The same numbers in every run.
struct Dice(u64);

impl Dice {
    fn unit(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 40) as f32 / 16_777_216.0
    }
    fn within(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.unit()
    }
    fn point(&mut self, size: f32) -> [f32; 3] {
        [0; 3].map(|_| self.within(-size, size))
    }
    /// Turned, mirrored, slanted and moved in any way.
    fn matrix(&mut self, size: f32, away: f32) -> Matrix {
        let mut m = [[0.0; 4]; 4];
        for column in m.iter_mut().take(3) {
            let [x, y, z] = self.point(size);
            *column = [x, y, z, 0.0];
        }
        let [x, y, z] = self.point(away);
        m[3] = [x, y, z, 1.0];
        m
    }
}

fn times(m: &Matrix, p: [f32; 4]) -> [f32; 4] {
    [0, 1, 2, 3].map(|r| m[0][r] * p[0] + m[1][r] * p[1] + m[2][r] * p[2] + m[3][r] * p[3])
}

fn place(m: &Matrix, [x, y, z]: [f32; 3]) -> [f32; 4] {
    times(m, [x, y, z, 1.0])
}

/// Looking along -z.
fn perspective(tall: f32, wide: f32, near: f32, far: f32) -> Matrix {
    let q = far / (near - far);
    [
        [1.0 / wide, 0.0, 0.0, 0.0],
        [0.0, 1.0 / tall, 0.0, 0.0],
        [0.0, 0.0, q, -1.0],
        [0.0, 0.0, near * q, 0.0],
    ]
}

fn orthographic(tall: f32, wide: f32, near: f32, far: f32) -> Matrix {
    let q = 1.0 / (near - far);
    [
        [1.0 / wide, 0.0, 0.0, 0.0],
        [0.0, 1.0 / tall, 0.0, 0.0],
        [0.0, 0.0, q, 0.0],
        [0.0, 0.0, near * q, 1.0],
    ]
}

fn cameras() -> [Matrix; 3] {
    [
        perspective(0.5, 0.9, 0.1, 60.0),
        perspective(2.0, 1.0, 0.01, 1000.0),
        orthographic(6.0, 9.0, -5.0, 40.0),
    ]
}

/// The sides of the clip volume that a point is behind.
fn behind(view: &Matrix, at: [f32; 4]) -> u32 {
    let [x, y, z, w] = times(view, at);
    let out = [w + x, w - x, w + y, w - y, z, w - z].map(|d| d < 0.0);
    out.iter()
        .rev()
        .fold(0, |bits, &b| bits << 1 | u32::from(b))
}

#[test]
fn a_box_with_anything_to_draw_is_seen() {
    let mut dice = Dice(1);
    let (mut left_out, mut kept) = (0, 0);
    for turn in 0..60_000 {
        let camera = &cameras()[turn % 3];
        let view = ClipView::new(camera);
        let points: Vec<_> = (0..3).map(|_| dice.point(3.0)).collect();
        let model = dice.matrix(1.5, 40.0);
        let around = Box3::around(points.iter().copied()).unwrap();
        // A triangle is certainly not drawn only when all its corners are behind one side.
        let hidden = points
            .iter()
            .fold(63, |all, &p| all & behind(camera, place(&model, p)));
        match view.sees(&around.placed(&model)) {
            true => kept += 1,
            false => {
                left_out += 1;
                assert_ne!(
                    hidden, 0,
                    "turn {turn} left out a triangle that may be drawn"
                );
            }
        }
    }
    assert!(
        left_out > 20_000 && kept > 5_000,
        "{left_out} left out, {kept} kept"
    );
}

#[test]
fn what_only_touches_the_view_is_seen() {
    let camera = orthographic(4.0, 4.0, 0.0, 10.0);
    let view = ClipView::new(&camera);
    let unit = Box3 {
        middle: [0.0; 3],
        half: [1.0; 3],
    };
    let seen = |[x, y, z]: [f32; 3]| {
        let model = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [x, y, z, 1.0],
        ];
        view.sees(&unit.placed(&model))
    };
    // Beside each side of the view, first touching it and then a little further out.
    let sides = [
        ([5.0, 0.0, -5.0], [5.01, 0.0, -5.0]),
        ([-5.0, 0.0, -5.0], [-5.01, 0.0, -5.0]),
        ([0.0, 5.0, -5.0], [0.0, 5.01, -5.0]),
        ([0.0, -5.0, -5.0], [0.0, -5.01, -5.0]),
        ([0.0, 0.0, 1.0], [0.0, 0.0, 1.01]),
        ([0.0, 0.0, -11.0], [0.0, 0.0, -11.01]),
    ];
    for (touching, away) in sides {
        assert!(seen(touching), "{touching:?}");
        assert!(!seen(away), "{away:?}");
    }
}

#[test]
fn room_can_be_added_around_a_view() {
    let camera = orthographic(4.0, 4.0, 0.0, 10.0);
    let point = |x: f32| Box3::around([[x, 0.0, -5.0]]).unwrap();
    let still = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let sees = |view: ClipView, x: f32| view.sees(&point(x).placed(&still));
    assert!(!sees(ClipView::new(&camera), 4.1));
    assert!(sees(ClipView::wider(&camera, [0.05, 0.0], 0.0), 4.1));
    assert!(!sees(ClipView::wider(&camera, [0.0, 0.05], 0.0), 4.1));
    assert!(sees(ClipView::wider(&camera, [0.0, 0.0], 0.2), 4.1));
    assert!(!sees(ClipView::wider(&camera, [0.0, 0.0], 0.2), 4.3));
}

#[test]
fn what_is_not_a_number_is_seen() {
    let view = ClipView::new(&cameras()[0]);
    let mut far = Dice(5).matrix(1.0, 1.0);
    far[3] = [9e3, 9e3, 9e3, 1.0];
    let unit = Box3 {
        middle: [0.0; 3],
        half: [1.0; 3],
    };
    assert!(!view.sees(&unit.placed(&far)));
    assert!(view.sees(&Box3::EVERYWHERE.placed(&far)));
    let odd = Box3::around([[0.0; 3], [f32::NAN, 0.0, 0.0]]).unwrap();
    assert_eq!(odd, Box3::EVERYWHERE);
    assert_eq!(Box3::EVERYWHERE.with(unit), Box3::EVERYWHERE);
    far[0][0] = f32::NAN;
    assert!(view.sees(&unit.placed(&far)));
}

#[test]
fn a_posed_part_stays_in_its_box() {
    let mut dice = Dice(7);
    for turn in 0..400 {
        let bones: Vec<[[f32; 4]; 3]> = (0..4)
            .map(|_| {
                let m = dice.matrix(1.2, 5.0);
                [0, 1, 2].map(|r| [m[0][r], m[1][r], m[2][r], m[3][r]])
            })
            .collect();
        let vertices: Vec<_> = (0..40)
            .map(|i| {
                let mut weights =
                    [0; 4].map(|_| dice.unit() * f32::from(u8::from(dice.unit() > 0.4)));
                let sum: f32 = weights.iter().sum();
                let total = dice.within(0.97, 1.03);
                weights = weights.map(|w| {
                    if sum > 0.0 && i % 7 != 0 {
                        w / sum * total
                    } else {
                        0.0
                    }
                });
                (dice.point(2.0), [0, 1, 2, 3], weights)
            })
            .collect();
        let morph = [0.3, 0.0, 0.1];
        let around =
            PosedBounds::new(vertices.iter().copied()).posed(|j| bones[usize::from(j)], morph);
        for (at, joints, weights) in vertices {
            let p = [0, 1, 2].map(|k| at[k] + morph[k] * dice.within(-1.0, 1.0));
            let sum: f32 = weights.iter().sum();
            let posed = [0, 1, 2].map(|r| {
                if sum <= 1e-4 {
                    return p[r];
                }
                let one = |j: u8| {
                    let row = bones[usize::from(j)][r];
                    row[0] * p[0] + row[1] * p[1] + row[2] * p[2] + row[3]
                };
                (0..4).map(|k| one(joints[k]) * weights[k]).sum()
            });
            for (k, at) in posed.into_iter().enumerate() {
                let out = (at - around.middle[k]).abs() - around.half[k];
                assert!(out <= 1e-4, "turn {turn}: {out} outside along {k}");
            }
        }
    }
}

#[test]
fn a_shadow_that_can_be_seen_keeps_what_casts_it() {
    let mut dice = Dice(11);
    let (mut needed, mut dropped) = (0, 0);
    for turn in 0..40_000 {
        let camera = &cameras()[turn % 3];
        let along = {
            let [x, y, z] = dice.point(1.0);
            let l = (x * x + y * y + z * z).sqrt().max(1e-3);
            [x / l, y / l, z / l]
        };
        // A shadow map with everything in it.
        let map = [
            [1e-4, 0.0, 0.0, 0.0],
            [0.0, 1e-4, 0.0, 0.0],
            [0.0, 0.0, 1e-4, 0.0],
            [0.0, 0.0, 0.5, 1.0],
        ];
        let aside = 0.25;
        let view = ShadowView::new(ClipView::new(camera), &map, along, aside);
        let model = dice.matrix(1.0, 30.0);
        let points: Vec<_> = (0..3).map(|_| dice.point(1.0)).collect();
        let around = Box3::around(points.iter().copied()).unwrap();
        if view.needs(&around.placed(&model)) {
            needed += 1;
            continue;
        }
        dropped += 1;
        for step in 0..60 {
            let [x, y, z, w] = place(&model, points[step % 3]);
            let far = step as f32 * step as f32 * 0.05;
            let [a, b, c] = dice.point(aside * 0.57);
            let lit = [
                x + along[0] * far + a,
                y + along[1] * far + b,
                z + along[2] * far + c,
                w,
            ];
            assert_ne!(behind(camera, lit), 0, "turn {turn}, step {step}");
        }
    }
    assert!(
        needed > 4_000 && dropped > 8_000,
        "{needed} needed, {dropped} dropped"
    );
}

#[test]
fn what_is_outside_the_shadow_map_is_not_needed() {
    let still = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let map = orthographic(2.0, 2.0, 0.0, 50.0);
    let view = ShadowView::new(ClipView::new(&cameras()[1]), &map, [0.0, 0.0, -1.0], 0.0);
    let needs = |x: f32| view.needs(&Box3::around([[x, 0.0, -10.0]]).unwrap().placed(&still));
    assert!(needs(1.9));
    assert!(!needs(2.1));
}
