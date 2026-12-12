//! Test 37 (shapes and maps contract, fixed rule 11): a `ChunkVault` keeps per-chunk state across
//! unload and reload, saves to JSON sorted by chunk, refuses malformed saves and hashes under `VLT1`.

use game::{HashState, StateHasher};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use world::ChunkCoord;
use world::stream::*;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Crates {
    count: u32,
    names: Vec<String>,
}

impl HashState for Crates {
    fn hash(&self, h: &mut StateHasher) {
        h.write(&self.count);
        h.write(&self.names);
    }
}

fn c(x: i32, y: i32) -> ChunkCoord {
    ChunkCoord { x, y }
}

fn crates(count: u32) -> Crates {
    Crates {
        count,
        names: (0..count).map(|i| format!("crate {i}")).collect(),
    }
}

fn hash<T: HashState>(value: &T) -> fixed::StateHash {
    let mut h = StateHasher::new();
    value.hash(&mut h);
    h.finish()
}

#[test]
fn chunk_vault_saves_state_across_unload() {
    // Unloading a chunk moves its entities into the vault; reloading takes them back out.
    let mut vault: ChunkVault<Crates> = ChunkVault::new();
    assert_eq!((vault.len(), vault.is_empty()), (0, true));
    let mut loaded: BTreeMap<ChunkCoord, Crates> = [
        (c(0, 0), crates(2)),
        (c(-1, 3), crates(1)),
        (c(2, -5), crates(3)),
    ]
    .into();
    for chunk in [c(2, -5), c(-1, 3)] {
        let state = loaded.remove(&chunk).unwrap();
        assert_eq!(vault.put(chunk, state), None);
    }
    assert_eq!(vault.len(), 2);
    assert_eq!(vault.get(c(-1, 3)), Some(&crates(1)));
    assert_eq!(vault.get(c(0, 0)), None);
    let order: Vec<ChunkCoord> = vault.iter().map(|(chunk, _)| chunk).collect();
    assert_eq!(order, vec![c(-1, 3), c(2, -5)]);
    assert_eq!(vault.put(c(-1, 3), crates(4)), Some(crates(1)));
    let back = vault.take(c(2, -5)).unwrap();
    assert_eq!(back, crates(3));
    assert_eq!(vault.take(c(2, -5)), None);
    assert_eq!(vault.len(), 1);

    // JSON round trip: equal value, equal hash, identical bytes, sorted by chunk whatever the
    // insertion order.
    let mut a: ChunkVault<Crates> = ChunkVault::new();
    let mut b: ChunkVault<Crates> = ChunkVault::new();
    let items = [
        (c(3, 3), crates(1)),
        (c(-7, 0), crates(0)),
        (c(0, -2), crates(2)),
    ];
    for (chunk, value) in items.iter().cloned() {
        a.put(chunk, value);
    }
    for (chunk, value) in items.iter().rev().cloned() {
        b.put(chunk, value);
    }
    assert_eq!(a, b);
    let json = serde_json::to_string(&a).unwrap();
    assert_eq!(json, serde_json::to_string(&b).unwrap());
    assert!(json.starts_with(r#"[[{"x":-7,"y":0},"#), "{json}");
    let loaded: ChunkVault<Crates> = serde_json::from_str(&json).unwrap();
    assert_eq!(loaded, a);
    assert_eq!(hash(&loaded), hash(&a));
    assert_eq!(serde_json::to_string(&loaded).unwrap(), json);

    // Unsorted or repeated chunks are refused.
    let one = r#"{"count":0,"names":[]}"#;
    let unsorted = format!(r#"[[{{"x":1,"y":0}},{one}],[{{"x":0,"y":0}},{one}]]"#);
    let repeated = format!(r#"[[{{"x":0,"y":0}},{one}],[{{"x":0,"y":0}},{one}]]"#);
    for bad in [unsorted, repeated] {
        assert!(
            serde_json::from_str::<ChunkVault<Crates>>(&bad).is_err(),
            "{bad}"
        );
    }

    // The hash writes the tag, the count, then each chunk and value in order.
    let mut expected = StateHasher::new();
    expected.write_u32(u32::from_le_bytes(*b"VLT1"));
    expected.write(&3usize);
    for (chunk, value) in [&items[1], &items[2], &items[0]] {
        expected.write(&(chunk.x, chunk.y));
        value.hash(&mut expected);
    }
    assert_eq!(hash(&a), expected.finish());
    let mut changed = a.clone();
    changed.put(c(3, 3), crates(2));
    assert_ne!(hash(&changed), hash(&a));
    let empty: ChunkVault<Crates> = ChunkVault::new();
    assert_ne!(hash(&empty), hash(&a));
}
