//! `Ray3::aabb_entry` gives the distance that `Ray3::intersect_aabb` gives, and both agree with slabs worked out here.

use fixed::{Aabb3, Fx, Ray3, Vec3Fx, rand, rand_below};

fn raw(v: Vec3Fx) -> [i128; 3] {
    [v.x, v.y, v.z].map(|c| i128::from(c.raw()))
}

/// The distance to the box, rounded to the nearest, from every slab at once and with fractions compared whole.
fn slow_entry(ray: Ray3, b: Aabb3) -> Option<Fx> {
    let (o, lo, hi) = (raw(ray.origin), raw(b.min), raw(b.max));
    let mut enters = vec![(0, 1)];
    let mut leaves = vec![(i128::from(ray.max_dist.raw()), 1)];
    for i in 0..3 {
        let d = i128::from(ray.dir_q30[i]);
        if d == 0 {
            if !(lo[i]..=hi[i]).contains(&o[i]) {
                return None;
            }
            continue;
        }
        let ends = [lo[i], hi[i]].map(|face| ((face - o[i]) * d.signum() * (1 << 30), d.abs()));
        let (near, far) = if d > 0 { (0, 1) } else { (1, 0) };
        enters.push(ends[near]);
        leaves.push(ends[far]);
    }
    for &(n, d) in &enters {
        if leaves.iter().any(|&(m, e)| n * e > m * d) {
            return None;
        }
    }
    let &(n, d) = enters
        .iter()
        .find(|&&(n, d)| enters.iter().all(|&(m, e)| n * e >= m * d))
        .unwrap();
    Some(Fx(((2 * n + d) / (2 * d)) as i32))
}

fn check(ray: Ray3, b: Aabb3) -> Option<Fx> {
    let want = slow_entry(ray, b);
    assert_eq!(ray.aabb_entry(b), want, "{ray:?} {b:?}");
    assert_eq!(ray.intersect_aabb(b).map(|h| h.toi), want, "{ray:?} {b:?}");
    want
}

fn int(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::from_int(x), Fx::from_int(y), Fx::from_int(z))
}

#[test]
fn rays_from_a_grid_agree_inside_outside_and_along_faces() {
    let b = Aabb3 {
        min: int(-1, -1, -1),
        max: int(1, 1, 1),
    };
    let (mut hits, mut inside) = (0, 0);
    for at in 0..125 {
        // The steps are whole, so many rays start on a face, an edge or a corner, or run along one.
        let from = int(at % 5 - 2, at / 5 % 5 - 2, at / 25 - 2);
        for way in 0..27 {
            let dir = int(way % 3 - 1, way / 3 % 3 - 1, way / 9 - 1);
            for far in [0, 1, 65_536, 300_000] {
                let Some(ray) = Ray3::new(from, dir, Fx(far)) else {
                    continue;
                };
                let found = check(ray, b);
                hits += u32::from(found.is_some());
                if b.contains(from) {
                    assert_eq!(found, Some(Fx::ZERO));
                    inside += 1;
                }
            }
        }
    }
    assert!(hits > inside && inside > 1000, "{hits} {inside}");
}

#[test]
fn a_ray_that_ends_at_the_box_just_reaches_it() {
    let b = Aabb3 {
        min: int(3, -1, -1),
        max: int(4, 1, 1),
    };
    let three = Fx::from_int(3);
    let ray = |far| Ray3::new(Vec3Fx::ZERO, Vec3Fx::X, far).unwrap();
    assert_eq!(check(ray(three), b), Some(three));
    assert_eq!(check(ray(Fx(three.raw() - 1)), b), None);
}

#[test]
fn random_rays_agree_near_and_at_the_ends_of_the_range() {
    let (mut hits, mut misses) = (0, 0);
    for seed in 0..20_000 {
        // From a fraction of a unit up to the whole range of the numbers.
        let reach = 1 << (8 + seed % 23);
        let num = |n| rand_below(rand(seed, 1, n, 5), 2 * reach) as i32 - reach as i32;
        let v = |n| Vec3Fx::new(Fx(num(n)), Fx(num(n + 1)), Fx(num(n + 2)));
        let b = Aabb3::from_points(&[v(0), v(3)]).unwrap();
        // Most are aimed near the box, and those of every third seed anywhere.
        let from = v(10);
        let mut dir = match seed % 3 {
            0 => v(6),
            _ => b
                .center()
                .sub_sat(from)
                .add_sat(v(6).scale_sat(Fx::ratio(1, 8))),
        };
        if seed.is_multiple_of(5) {
            dir.x = Fx::ZERO;
        }
        if seed.is_multiple_of(7) {
            dir.y = Fx::ZERO;
        }
        let far = Fx(num(9).abs().saturating_mul(2));
        let Some(ray) = Ray3::new(from, dir, far) else {
            continue;
        };
        match check(ray, b) {
            Some(_) => hits += 1,
            None => misses += 1,
        }
    }
    assert!(hits > 2000 && misses > 2000, "{hits} {misses}");
}
