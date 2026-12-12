//! Test 36 (shapes and maps contract, fixed rule 10): residency plans are a pure function of the
//! committed resident set and the focuses, independent of how the focus map was built, with
//! hysteresis between `load` and `keep`; plans commit only from the current revision; the config,
//! focus, worst-case and bounds checks hold; and residency saves and hashes its state.

use fixed::{Fx, WorldPos};
use game::{HashState, StateHasher};
use std::collections::{BTreeMap, BTreeSet};
use world::ChunkCoord;
use world::shapes::ChunkBounds;
use world::stream::*;

fn config() -> StreamConfig {
    StreamConfig {
        max_focuses: 4,
        max_resident: 4 * 11 * 11,
        min_load: 1,
        bounds: None,
    }
}

/// A focus in the middle of tile chunk `(cx, cy)`.
fn focus(cx: i32, cy: i32, load: u8, keep: u8) -> Focus {
    Focus {
        at: WorldPos::from_units(Fx::from_int(cx * 16 + 8), Fx::from_int(cy * 16 + 3)),
        load,
        keep,
    }
}

fn c(x: i32, y: i32) -> ChunkCoord {
    ChunkCoord { x, y }
}

fn cheb(a: ChunkCoord, b: ChunkCoord) -> u32 {
    a.x.abs_diff(b.x).max(a.y.abs_diff(b.y))
}

/// Rule 10 written out: `want ∪ (resident ∩ keep)`, with focus chunks given directly.
fn formula(
    resident: &BTreeSet<ChunkCoord>,
    focuses: &[(ChunkCoord, u8, u8)],
) -> BTreeSet<ChunkCoord> {
    let mut out: BTreeSet<ChunkCoord> = resident
        .iter()
        .copied()
        .filter(|&r| {
            focuses
                .iter()
                .any(|&(f, _, keep)| cheb(r, f) <= u32::from(keep))
        })
        .collect();
    for &(f, load, _) in focuses {
        let l = i32::from(load);
        for x in f.x - l..=f.x + l {
            for y in f.y - l..=f.y + l {
                out.insert(c(x, y));
            }
        }
    }
    out
}

struct Lcg(u64);

impl Lcg {
    fn next(&mut self, below: u32) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % u64::from(below)) as u32
    }
}

fn hash(residency: &Residency) -> fixed::StateHash {
    let mut h = StateHasher::new();
    residency.hash(&mut h);
    h.finish()
}

#[test]
fn residency_plans_are_order_independent_within_a_tick() {
    // Every order of building the focus map, and any relabeling of the IDs, gives the same chunks.
    let parts = [focus(0, 0, 1, 3), focus(5, 1, 2, 2), focus(-3, -4, 1, 4)];
    let mut base = Residency::new(config()).unwrap();
    let first: BTreeMap<FocusId, Focus> = (0..3).map(|i| (FocusId(i), parts[i as usize])).collect();
    base.commit(base.plan(&first).unwrap()).unwrap();
    let moved = [focus(1, 0, 1, 3), focus(5, 2, 2, 2), focus(-3, -3, 1, 4)];
    let reference = base
        .plan(&(0..3).map(|i| (FocusId(i), moved[i as usize])).collect())
        .unwrap();
    for order in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        let mut map = BTreeMap::new();
        for i in order {
            map.insert(FocusId(i as u32), moved[i]);
        }
        assert_eq!(base.plan(&map).unwrap(), reference);
        let relabeled: BTreeMap<FocusId, Focus> = order
            .iter()
            .enumerate()
            .map(|(k, &i)| (FocusId(100 + k as u32 * 7), moved[i]))
            .collect();
        let plan = base.plan(&relabeled).unwrap();
        assert_eq!(
            (&plan.resident, &plan.loaded, &plan.unloaded),
            (&reference.resident, &reference.loaded, &reference.unloaded)
        );
    }

    // Random histories: every plan equals the formula over the committed set, lists the
    // differences ascending, and a plan that is never committed changes nothing.
    let mut rng = Lcg(7);
    let mut residency = Residency::new(config()).unwrap();
    for _ in 0..200 {
        let count = rng.next(5);
        let mut map = BTreeMap::new();
        let mut raw = Vec::new();
        for i in 0..count {
            let keep = 1 + rng.next(5) as u8;
            let load = 1 + rng.next(u32::from(keep)) as u8;
            let (x, y) = (rng.next(13) as i32 - 6, rng.next(13) as i32 - 6);
            map.insert(FocusId(rng.next(1000) * 4 + i), focus(x, y, load, keep));
            raw.push((c(x, y), load, keep));
        }
        let before: BTreeSet<ChunkCoord> = residency.resident().collect();
        let plan = residency.plan(&map).unwrap();
        let expected = formula(&before, &raw);
        assert_eq!(plan.resident, expected);
        let unloaded: Vec<_> = before.difference(&expected).copied().collect();
        let loaded: Vec<_> = expected.difference(&before).copied().collect();
        assert_eq!(
            (plan.unloaded.clone(), plan.loaded.clone()),
            (unloaded, loaded)
        );
        let saved = (residency.clone(), hash(&residency));
        if rng.next(4) == 0 {
            assert_eq!((residency.clone(), hash(&residency)), saved);
            continue;
        }
        residency.commit(plan).unwrap();
        assert_eq!(residency.resident().collect::<BTreeSet<_>>(), expected);
        assert_eq!(residency.focuses(), &map);
        assert!(expected.iter().all(|&chunk| residency.is_resident(chunk)));
    }

    // Hysteresis: a focus that steps one chunk keeps what lies within `keep`, then drops it.
    let mut walk = Residency::new(config()).unwrap();
    let at = |x| BTreeMap::from([(FocusId(1), focus(x, 0, 1, 2))]);
    walk.commit(walk.plan(&at(0)).unwrap()).unwrap();
    let step = walk.plan(&at(1)).unwrap();
    assert!(step.unloaded.is_empty());
    assert_eq!(step.loaded, vec![c(2, -1), c(2, 0), c(2, 1)]);
    walk.commit(step).unwrap();
    assert!(walk.is_resident(c(-1, 0)));
    let away = walk.plan(&at(2)).unwrap();
    assert_eq!(away.unloaded, vec![c(-1, -1), c(-1, 0), c(-1, 1)]);

    // Two histories reaching the same focuses differ exactly as the formula says.
    let mut direct = Residency::new(config()).unwrap();
    direct.commit(direct.plan(&at(2)).unwrap()).unwrap();
    assert_ne!(direct, walk.clone());
    let walked: BTreeSet<_> = walk.resident().collect();
    let mut walk2 = walk.clone();
    walk2.commit(away).unwrap();
    assert_eq!(
        walk2.resident().collect::<BTreeSet<_>>(),
        formula(&walked, &[(c(2, 0), 1, 2)])
    );
    let three: BTreeSet<_> = direct.resident().collect();
    assert_eq!(three, formula(&BTreeSet::new(), &[(c(2, 0), 1, 2)]));
    assert_eq!(walk2.resident().collect::<BTreeSet<_>>().len(), 9 + 3);
    assert_eq!(three.len(), 9);

    // Only a plan from the current revision commits; a forged one is refused too.
    let mut stale = Residency::new(config()).unwrap();
    let old = stale.plan(&at(0)).unwrap();
    stale.commit(stale.plan(&at(5)).unwrap()).unwrap();
    let snapshot = stale.clone();
    assert_eq!(stale.commit(old), Err(StreamError::StalePlan));
    let mut forged = stale.plan(&at(5)).unwrap();
    forged.resident.insert(c(40, 40));
    assert_eq!(stale.commit(forged), Err(StreamError::StalePlan));
    assert_eq!(stale, snapshot);

    // Checks: focus count, load and keep, min_load, worst case, bounds, off-grid positions.
    let strict = StreamConfig {
        max_focuses: 2,
        max_resident: 2 * 9 * 9,
        min_load: 2,
        bounds: Some(ChunkBounds {
            min: c(-10, -10),
            end: c(10, 10),
        }),
    };
    let r = Residency::new(strict).unwrap();
    let one = |f: Focus| BTreeMap::from([(FocusId(3), f)]);
    assert_eq!(
        r.plan(&one(focus(0, 0, 1, 2))),
        Err(StreamError::LoadTooSmall(FocusId(3)))
    );
    assert_eq!(
        r.plan(&one(focus(0, 0, 3, 2))),
        Err(StreamError::InvalidFocus(FocusId(3)))
    );
    assert_eq!(
        r.plan(&one(focus(0, 0, 2, 33))),
        Err(StreamError::InvalidFocus(FocusId(3)))
    );
    let big = BTreeMap::from([
        (FocusId(1), focus(0, 0, 2, 2)),
        (FocusId(2), focus(0, 0, 2, 6)),
    ]);
    let worst = StreamError::TooManyResident {
        worst: 25 + 169,
        max: 162,
    };
    assert_eq!(r.plan(&big), Err(worst));
    let many = (0..3).map(|i| (FocusId(i), focus(0, 0, 2, 2))).collect();
    assert_eq!(r.plan(&many), Err(StreamError::TooManyFocuses));
    assert!(r.plan(&one(focus(7, 0, 2, 2))).is_ok());
    assert!(r.plan(&one(focus(0, -8, 2, 2))).is_ok());
    assert_eq!(
        r.plan(&one(focus(8, 0, 2, 2))),
        Err(StreamError::OutsideBounds(FocusId(3)))
    );
    assert_eq!(
        r.plan(&one(focus(0, -9, 2, 2))),
        Err(StreamError::OutsideBounds(FocusId(3)))
    );
    let mut off = focus(0, 0, 2, 2);
    off.at.local[0] = Fx(-1);
    assert_eq!(
        r.plan(&one(off)),
        Err(StreamError::InvalidFocus(FocusId(3)))
    );
    let edge = Focus {
        at: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        load: 2,
        keep: 2,
    };
    let near_edge = WorldPos {
        chunk: [i32::MAX, 0],
        ..edge.at
    };
    let loose = Residency::new(config()).unwrap();
    let far = BTreeMap::from([(
        FocusId(1),
        Focus {
            at: near_edge,
            ..edge
        },
    )]);
    assert_eq!(loose.plan(&far), Err(StreamError::InvalidFocus(FocusId(1))));
    for bad in [
        StreamConfig {
            max_focuses: 0,
            ..config()
        },
        StreamConfig {
            max_resident: 0,
            ..config()
        },
        StreamConfig {
            min_load: 33,
            ..config()
        },
        StreamConfig {
            bounds: Some(ChunkBounds {
                min: c(0, 0),
                end: c(0, 5),
            }),
            ..config()
        },
    ] {
        assert_eq!(Residency::new(bad), Err(StreamError::InvalidConfig));
    }

    // Saves and hashes: a JSON round trip keeps equality and the hash; the hash follows content.
    let json = serde_json::to_string(&walk2).unwrap();
    let back: Residency = serde_json::from_str(&json).unwrap();
    assert_eq!(back, walk2);
    assert_eq!(hash(&back), hash(&walk2));
    assert_eq!(serde_json::to_string(&back).unwrap(), json);
    assert_ne!(hash(&walk2), hash(&walk));
    let mut relabel = walk2.clone();
    let plan = relabel
        .plan(&BTreeMap::from([(FocusId(2), focus(2, 0, 1, 2))]))
        .unwrap();
    relabel.commit(plan).unwrap();
    assert_ne!(hash(&relabel), hash(&walk2));
    let mut tampered: serde_json::Value = serde_json::from_str(&json).unwrap();
    let extra = serde_json::Value::from(serde_json::Map::from_iter([
        ("x".to_string(), serde_json::Value::from(9)),
        ("y".to_string(), serde_json::Value::from(9)),
    ]));
    tampered["resident"].as_array_mut().unwrap().push(extra);
    assert!(serde_json::from_value::<Residency>(tampered).is_err());

    // Prefetch hints the ring beyond `load`, nearest first, and changes nothing.
    let hint = walk2.prefetch(1);
    assert!(hint.iter().all(|&chunk| !walk2.is_resident(chunk)));
    assert!(hint.iter().all(|&chunk| cheb(chunk, c(2, 0)) == 2));
    assert_eq!(hint.len(), 5 * 5 - 9 - 3);
    assert!(walk2.prefetch(0).is_empty());
}
