//! OP-13: join codes come from the operating system's random source, not a generator seeded once.

use netplay::lobby::frames::code_from_random;
use std::collections::BTreeSet;

#[test]
fn os_random_values_are_all_different() {
    let mut random = netplay_native::os_random();
    let values: BTreeSet<u64> = (0..256).map(|_| random()).collect();
    assert_eq!(
        values.len(),
        256,
        "256 draws from the operating system repeat a value"
    );
}

#[test]
fn os_random_differences_are_not_constant() {
    // A generator stepped by a fixed increment and mixed (SplitMix64) is recoverable from its outputs; consecutive
    // OS draws share no fixed relation, so neither their differences nor their xors repeat.
    let mut random = netplay_native::os_random();
    let draws: Vec<u64> = (0..64).map(|_| random()).collect();
    let xors: BTreeSet<u64> = draws.windows(2).map(|w| w[0] ^ w[1]).collect();
    assert!(xors.len() > 60, "consecutive draws are related: {xors:?}");
}

#[test]
fn os_random_makes_distinct_join_codes() {
    let mut random = netplay_native::os_random();
    let codes: BTreeSet<String> = (0..64).map(|_| code_from_random(random())).collect();
    assert!(
        codes.len() >= 63,
        "join codes from the OS repeat: {codes:?}"
    );
}
