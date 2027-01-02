//! The compact form of a game's state: everything that serde derives reads back, and damaged bytes are refused.

use gameboy::codec::{CodecError, read, write};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
enum Foe {
    Asleep,
    Hunting(i16),
    Patrol { from: (i32, i32), loops: bool },
    Pair(u8, char),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Id(u64);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct State {
    lives: u8,
    at: [i32; 2],
    far: i64,
    name: String,
    foes: Vec<Foe>,
    owner: Option<Id>,
    none: Option<Id>,
    seen: BTreeMap<u16, bool>,
    nothing: (),
}

fn state() -> State {
    State {
        lives: 3,
        at: [-7, i32::MAX],
        far: i64::MIN,
        name: "Ärger".into(),
        foes: vec![
            Foe::Asleep,
            Foe::Hunting(-300),
            Foe::Patrol {
                from: (1, -1),
                loops: true,
            },
            Foe::Pair(9, 'ß'),
        ],
        owner: Some(Id(1 << 40)),
        none: None,
        seen: [(1, true), (500, false)].into(),
        nothing: (),
    }
}

fn bytes() -> Vec<u8> {
    let mut out = Vec::new();
    write(&state(), &mut out).unwrap();
    out
}

#[test]
fn a_state_with_every_kind_of_field_reads_back() {
    assert_eq!(read::<State>(&bytes()), Ok(state()));
}

#[test]
fn numbers_take_their_own_size_and_names_take_none() {
    #[derive(Serialize)]
    struct Small {
        long_name_of_a_field: u32,
        flag: bool,
    }
    let small = Small {
        long_name_of_a_field: 0x0403_0201,
        flag: true,
    };
    let mut out = vec![0xAA];
    write(&small, &mut out).unwrap();
    assert_eq!(out, [0xAA, 1, 2, 3, 4, 1]);
}

#[test]
fn bytes_that_are_cut_or_too_long_are_refused() {
    let whole = bytes();
    for len in 0..whole.len() {
        assert_eq!(read::<State>(&whole[..len]), Err(CodecError), "{len} bytes");
    }
    let longer = [&whole[..], &[0]].concat();
    assert_eq!(read::<State>(&longer), Err(CodecError));
}

#[test]
fn damaged_bytes_never_panic() {
    let whole = bytes();
    for at in 0..whole.len() {
        for value in [0, 1, 0x7F, 0xFF] {
            let mut damaged = whole.clone();
            damaged[at] = value;
            let _ = read::<State>(&damaged);
        }
    }
}
