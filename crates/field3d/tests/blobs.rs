//! Blobs: up to 32 balls and capsules that melt together, and the rays that a game shoots at them.

use field3d::{Blob3, BlobFull3};
use fixed::{Fx, Ray3, Rng, Vec3Fx};

fn mm(n: i32) -> Fx {
    Fx::ratio(n, 1000)
}

fn any(rng: &mut Rng, reach: i32) -> Vec3Fx {
    let mut one = || mm((rng.next_u32() % (2 * reach as u32)) as i32 - reach);
    Vec3Fx::new(one(), one(), one())
}

/// Some balls and capsules within about two metres.
fn blob(rng: &mut Rng, parts: usize) -> Blob3 {
    let mut blob = Blob3::new(mm((rng.next_u32() % 700) as i32));
    for i in 0..parts {
        let (at, radius) = (any(rng, 1000), mm(150 + (rng.next_u32() % 400) as i32));
        let to = if i % 3 == 0 { any(rng, 1000) } else { at };
        blob.capsule(at, to, radius, i as u8).unwrap();
    }
    blob
}

#[test]
fn a_blob_has_32_parts_at_most() {
    let mut full = blob(&mut Rng::new(1), 32);
    let before = full.clone();
    assert_eq!(full.ball(Vec3Fx::ZERO, Fx::ONE, 0), Err(BlobFull3));
    assert_eq!(full, before);
    let text = serde_json::to_string(&full).unwrap();
    assert_eq!(serde_json::from_str::<Blob3>(&text).unwrap(), full);
    let part = r#"{"from":[0,0,0],"to":[0,0,0],"radius":65536}"#;
    let saved = |parts: usize| {
        format!(
            r#"{{"blend":-5,"parts":[{}]}}"#,
            vec![part; parts].join(",")
        )
    };
    let read = |parts| serde_json::from_str::<Blob3>(&saved(parts));
    assert_eq!(read(32).unwrap().blend(), Fx::ZERO);
    let error = read(33).unwrap_err().to_string();
    assert!(error.contains("a blob has at most 32 parts"), "{error}");
}

#[test]
fn parts_melt_together_where_they_are_near() {
    let mut two = Blob3::new(mm(600));
    let aside = |n| Vec3Fx::new(mm(n), Fx::ZERO, Fx::ZERO);
    two.ball(aside(-550), mm(500), 3).unwrap();
    two.ball(aside(550), mm(500), 4).unwrap();
    // The balls are a tenth of a metre apart, and the blend closes the gap.
    assert!(two.distance(Vec3Fx::ZERO) < Fx::ZERO);
    let mut apart = Blob3::new(Fx::ZERO);
    for part in two.parts() {
        apart.ball(part.from, part.radius, part.material).unwrap();
    }
    assert!((apart.distance(Vec3Fx::ZERO) - mm(50)).abs() <= Fx(4));
    assert_eq!(two.shape().unwrap().material_at(aside(200)), 4);
}

#[test]
fn a_box_holds_all_of_a_blob() {
    let mut rng = Rng::new(5);
    for n in 0..60 {
        let blob = blob(&mut rng, 1 + n % 32);
        let bounds = blob.bounds().unwrap();
        for _ in 0..400 {
            let p = any(&mut rng, 3000);
            assert!(bounds.contains(p) || blob.distance(p) > Fx::ZERO, "{p:?}");
        }
    }
    // Many parts in one place melt outward the farthest.
    let mut heap = Blob3::new(Fx::ONE);
    for _ in 0..32 {
        heap.ball(Vec3Fx::ZERO, Fx::ONE, 0).unwrap();
    }
    let out = Vec3Fx::new(heap.bounds().unwrap().max.x, Fx::ZERO, Fx::ZERO);
    assert!(heap.distance(out) >= Fx::ZERO && out.x <= Fx::from_int(2));
    assert!(heap.distance(Vec3Fx::new(mm(1700), Fx::ZERO, Fx::ZERO)) < Fx::ZERO);
}

#[test]
fn rays_stop_at_the_surface() {
    let (mut rng, mut hits) = (Rng::new(9), 0);
    for n in 0..300 {
        let blob = blob(&mut rng, 1 + n % 12);
        let (from, to) = (any(&mut rng, 4000), any(&mut rng, 900));
        let Some(ray) = Ray3::new(from, to.sub_sat(from), Fx::from_int(8)) else {
            continue;
        };
        if blob.distance(from) <= Fx::ZERO {
            continue;
        }
        let along = |t: Fx| {
            let [x, y, z] = ray
                .dir_q30
                .map(|d| Fx(((i64::from(d) * i64::from(t.0)) >> 30) as i32));
            from.add_sat(Vec3Fx::new(x, y, z))
        };
        let hit = blob.raycast(ray);
        let end = hit.map_or(ray.max_dist, |hit| hit.toi);
        // Nothing solid before the hit, or on the whole way.
        for i in 0..200 {
            let t = Fx((i64::from(end.0) * i / 200) as i32);
            assert!(blob.distance(along(t)) > Fx::ZERO, "{n}: {t:?} of {end:?}");
        }
        if let Some(hit) = hit {
            hits += 1;
            assert_eq!(hit.point, along(hit.toi));
            assert!(blob.distance(hit.point).abs() <= mm(2), "{n}");
            assert!((hit.normal.length() - Fx::ONE).abs() < mm(2), "{n}");
            let out = hit.point.add_sat(hit.normal.scale_sat(mm(20)));
            // Less far where two parts meet in a crease.
            assert!(blob.distance(out) > mm(3), "{n}: the normal points out");
        }
    }
    assert!(hits > 150, "{hits}");
}

#[test]
fn rays_from_inside_past_the_end_and_at_nothing() {
    let mut ball = Blob3::new(Fx::ZERO);
    let ray = |x: i32, far: i32| {
        let from = Vec3Fx::new(mm(x), Fx::ZERO, Fx::ZERO);
        Ray3::new(from, Vec3Fx::X, mm(far)).unwrap()
    };
    assert_eq!(ball.raycast(ray(-3000, 9000)), None);
    ball.ball(Vec3Fx::ZERO, Fx::ONE, 0).unwrap();
    assert_eq!(ball.raycast(ray(0, 9000)).unwrap().toi, Fx::ZERO);
    assert_eq!(ball.raycast(ray(-3000, 1990)), None);
    let hit = ball.raycast(ray(-3000, 2010)).unwrap();
    assert!((hit.toi - Fx::from_int(2)).abs() < mm(2));
    assert_eq!(ball.raycast(ray(1100, 9000)), None);
}

#[test]
fn every_platform_finds_the_same_places() {
    let (mut rng, mut h) = (Rng::new(77), 0xcbf2_9ce4_8422_2325_u64);
    for n in 0..200 {
        let blob = blob(&mut rng, 1 + n % 32);
        let from = any(&mut rng, 4000);
        let ray = Ray3::new(from, blob.parts()[0].from.sub_sat(from), Fx::from_int(9)).unwrap();
        let hit = blob.raycast(ray).unwrap();
        for v in [
            hit.toi,
            hit.point.x,
            hit.point.y,
            hit.normal.x,
            hit.normal.z,
        ] {
            h = (h ^ u64::from(v.0 as u32)).wrapping_mul(0x100_0000_01b3);
        }
    }
    assert_eq!(h, 0x3549_eed6_99df_3010, "{h:#x}");
}
