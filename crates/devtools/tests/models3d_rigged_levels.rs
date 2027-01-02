//! Simpler versions of a rigged mesh that a game makes: what they keep, and from where they are shown.

use devtools::models3d_lod::rigged_lods;
use fixed::{Fx, Vec2Fx, Vec3Fx};
use game::Rgba;
use game::d3::{GeneratedMesh3d, MeshData3d, RiggedMesh3d, SkinWeights3d};
use std::collections::{BTreeMap, BTreeSet};

/// Positions along each side of the sheet.
const SIDE: u32 = 33;

/// A sheet 4 units wide, with bumps of up to twice `bump` tenths.
fn sheet(bump: i32) -> MeshData3d {
    let mut data = MeshData3d::default();
    for i in 0..SIDE * SIDE {
        let (x, y) = ((i % SIDE) as i32, (i / SIDE) as i32);
        let wave = (x * x * 7 + y * y * 11 + x * y * 5) % 3 * bump;
        let place = |n| Fx::ratio(n - 16, 8);
        data.positions
            .push(Vec3Fx::new(place(x), place(y), Fx::ratio(wave, 10)));
        if x > 0 && y > 0 {
            data.indices
                .extend([i - SIDE - 1, i - SIDE, i, i, i - 1, i - SIDE - 1]);
        }
    }
    data
}

fn rigged(data: MeshData3d, skin: impl Fn(u32) -> SkinWeights3d) -> RiggedMesh3d {
    let skin = (0..SIDE * SIDE).map(skin).collect();
    RiggedMesh3d::new(GeneratedMesh3d::new(data).unwrap(), skin).unwrap()
}

/// Eleven bands across the sheet, each with weights of its own.
fn bands(i: u32) -> SkinWeights3d {
    SkinWeights3d::between(3, 7, Fx::ratio((i / SIDE / 3) as i32, 10))
}

fn flat() -> RiggedMesh3d {
    rigged(sheet(0), bands)
}

fn used(indices: &[u32]) -> BTreeSet<u32> {
    indices.iter().copied().collect()
}

/// How often each line between two positions is a side of a triangle.
fn sides(indices: &[u32]) -> BTreeMap<[u32; 2], u32> {
    let mut sides = BTreeMap::new();
    for t in indices.chunks_exact(3) {
        for [a, b] in [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]] {
            *sides.entry([a.min(b), a.max(b)]).or_default() += 1;
        }
    }
    sides
}

#[test]
fn versions_are_half_and_a_quarter_with_the_same_edge() {
    let mesh = flat();
    let full = &mesh.mesh().data().indices;
    let levels = rigged_lods(&mesh, &[0.5, 0.25]);
    assert_eq!(levels.len(), 2);
    let edge = |indices: &[u32]| -> BTreeSet<[u32; 2]> {
        let open = sides(indices).into_iter().filter(|s| s.1 == 1);
        open.map(|s| s.0).collect()
    };
    assert_eq!(edge(full).len(), 4 * (SIDE as usize - 1));
    for ((_, level), share) in levels.iter().zip([2, 4]) {
        let wanted = full.len() / share;
        assert!(
            (wanted - 6..=wanted).contains(&level.len()),
            "{}",
            level.len()
        );
        assert_eq!(edge(level), edge(full));
        assert!(sides(level).values().all(|&n| n <= 2));
    }
    assert_eq!(rigged_lods(&mesh, &[0.25, 2.0, 0.5, f32::NAN, 0.5]), levels);
}

/// A position goes only to one with its own weights, so each way to share out the joints is left somewhere. The edge, where
/// every position stays, has one that is nowhere else.
#[test]
fn no_position_takes_the_weights_of_another() {
    let inside = |i: u32| {
        [i % SIDE, i / SIDE]
            .iter()
            .all(|n| (1..SIDE - 1).contains(n))
    };
    let skin = |i| {
        let edge = SkinWeights3d::one(5);
        if inside(i) { bands(i) } else { edge }
    };
    let levels = rigged_lods(&rigged(sheet(0), skin), &[0.5, 0.1, 0.01]);
    let (_, coarsest) = levels.last().unwrap();
    let left: BTreeSet<u32> = used(coarsest).into_iter().filter(|&i| inside(i)).collect();
    let ways: BTreeSet<u32> = left.iter().map(|i| i / SIDE / 3).collect();
    assert_eq!(ways, (0..11).collect());
    assert!(left.len() < 100, "{}", left.len());

    let all_differ = rigged(sheet(0), |i| SkinWeights3d::between(3, 7, Fx(i as i32 + 1)));
    assert!(rigged_lods(&all_differ, &[0.5, 0.25]).is_empty());
}

/// On a flat sheet, half of the size in the picture for each. On a rough one, farther away, since its error shows.
#[test]
fn versions_wait_until_they_are_small() {
    let starts = |bump| -> Vec<f64> {
        let levels = rigged_lods(&rigged(sheet(bump), bands), &[0.6, 0.5, 0.4]);
        levels
            .iter()
            .map(|(d, _)| f64::from(d.0) / 65_536.0)
            .collect()
    };
    // Half of the diagonal of the sheet, 8 times.
    let first = 8.0 * 8f64.sqrt();
    let flat = starts(0);
    assert_eq!(flat.len(), 3);
    for (start, times) in flat.iter().zip([1.0, 2.0, 4.0]) {
        let wanted = first * times;
        assert!((wanted - 0.01..wanted * 1.01).contains(start), "{flat:?}");
    }
    let rough = starts(3);
    assert!(
        !rough.is_empty() && rough.iter().zip(&flat).all(|(w, f)| *w > f * 2.0),
        "{rough:?}"
    );
}

/// What a position has of its own, in colour or in place in the textures, is not lost.
#[test]
fn colours_and_textures_stay() {
    // Numbers from 0 to 255 that follow no pattern.
    let wild = |i: u32| {
        let mixed = (i + 1).wrapping_mul(2_654_435_761);
        ((mixed ^ (mixed >> 15)).wrapping_mul(i * 2 + 1) >> 24) as u8
    };
    let places = 0..SIDE * SIDE;
    let mut colored = sheet(0);
    let spot = |i| Rgba::rgb(wild(i), wild(i + 7), wild(i + 99));
    colored.colors = places.clone().map(spot).collect();
    let kept = |data| -> usize {
        let levels = rigged_lods(&rigged(data, bands), &[0.5]);
        levels.first().map_or(usize::MAX, |(_, level)| level.len())
    };
    let most = sheet(0).indices.len() * 2 / 3;
    let (plain, colored) = (kept(sheet(0)), kept(colored));
    assert!(
        plain < most && colored > most,
        "{plain} {colored} of {most}"
    );
    let mut mapped = sheet(0);
    // The texture once across the sheet, and bent by up to an eighth of it.
    let spot = |i| {
        let [across, up] = [i % SIDE, i / SIDE].map(|n| Fx::ratio(n as i32, 32));
        Vec2Fx::new(across + Fx::ratio(i32::from(wild(i)), 2040), up)
    };
    mapped.uvs = places.map(spot).collect();
    let mapped = kept(mapped);
    assert!(mapped > most, "{mapped} of {most}");
}
