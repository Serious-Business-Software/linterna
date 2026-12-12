//! Hit sparks: a bounded list of a game's own short-lived effects that drops the oldest at its cap, expires each
//! item by its own lifetime, hashes its items in order and saves as a plain sequence; and a ready-made spark burst
//! for games that want shape particles.

use game::{EmitterConfig, HashState, HitSparks, Spark, StateHasher};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Pop {
    born: u64,
    big: bool,
}

impl Spark for Pop {
    fn born(&self) -> u64 {
        self.born
    }
}

impl HashState for Pop {
    fn hash(&self, h: &mut StateHasher) {
        h.write(&(self.big, self.born));
    }
}

fn pop(born: u64, big: bool) -> Pop {
    Pop { born, big }
}

#[test]
fn the_oldest_goes_first_at_the_cap() {
    let mut sparks: HitSparks<Pop, 3> = HitSparks::new();
    assert!(sparks.is_empty());
    for born in 1..=5 {
        sparks.push(pop(born, false));
    }
    assert_eq!(sparks.len(), 3);
    let born: Vec<u64> = sparks.iter().map(|p| p.born).collect();
    assert_eq!(born, [3, 4, 5]);
}

#[test]
fn each_item_expires_by_its_own_lifetime() {
    let mut sparks: HitSparks<Pop, 8> = HitSparks::new();
    sparks.push(pop(10, true));
    sparks.push(pop(10, false));
    sparks.push(pop(12, false));
    let life = |p: &Pop| if p.big { 6 } else { 3 };
    sparks.expire(12, life);
    assert_eq!(sparks.len(), 3, "nothing has lived its lifetime yet");
    sparks.expire(13, life);
    assert_eq!(
        sparks.iter().copied().collect::<Vec<_>>(),
        [pop(10, true), pop(12, false)]
    );
    sparks.expire(15, life);
    assert_eq!(sparks.iter().copied().collect::<Vec<_>>(), [pop(10, true)]);
    sparks.expire(16, life);
    assert!(sparks.is_empty());
    assert_eq!(sparks.len(), 0);
}

#[test]
fn the_hash_is_the_items_in_order() {
    let mut sparks: HitSparks<Pop, 4> = HitSparks::new();
    sparks.push(pop(2, true));
    sparks.push(pop(7, false));
    let mut a = StateHasher::new();
    sparks.hash_into(&mut a);
    let mut b = StateHasher::new();
    for p in [pop(2, true), pop(7, false)] {
        p.hash(&mut b);
    }
    assert_eq!(a.finish(), b.finish());
    let mut empty = StateHasher::new();
    HitSparks::<Pop, 4>::new().hash_into(&mut empty);
    assert_eq!(
        empty.finish(),
        StateHasher::new().finish(),
        "no length is written"
    );
}

#[test]
fn sparks_save_as_a_plain_sequence() {
    let mut sparks: HitSparks<Pop, 2> = HitSparks::new();
    sparks.push(pop(4, false));
    sparks.push(pop(5, true));
    let json = serde_json::to_string(&sparks).unwrap();
    assert_eq!(json, r#"[{"born":4,"big":false},{"born":5,"big":true}]"#);
    let loaded: HitSparks<Pop, 2> = serde_json::from_str(&json).unwrap();
    assert_eq!(loaded, sparks);
    let three = r#"[{"born":1,"big":false},{"born":2,"big":false},{"born":3,"big":false}]"#;
    let err = serde_json::from_str::<HitSparks<Pop, 2>>(three).unwrap_err();
    assert!(err.to_string().contains("cap"), "{err}");
}

#[test]
fn the_ready_made_spark_burst_is_valid() {
    let config = EmitterConfig::hit_sparks();
    config.validate().unwrap();
    assert_eq!(config.spawn_rate, "0", "a burst, not a stream");
    assert!(!config.colors.is_empty());
}
