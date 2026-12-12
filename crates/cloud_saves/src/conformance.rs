//! The checks every [`CloudBackend`] must pass, so sync can rely on them whatever the provider. An adapter crate's
//! own test calls [`check`]; for a live service, that is a test its owner runs by hand.

use crate::{CloudBackend, CloudError, Expect, RemoteSlot, SlotMeta, Version};

type Case<B> = fn(&mut B, &mut B, &str, &mut Vec<String>) -> Result<(), String>;

/// Runs every case. For each, `make` gets a fresh game name and returns two handles on the same store (two
/// devices on one account); `cleanup` is then called with that name. Returns notes on what was skipped or is
/// merely reported, or the first case that failed and why.
pub fn check<B: CloudBackend>(
    mut make: impl FnMut(&str) -> (B, B),
    mut cleanup: impl FnMut(&str),
) -> Result<Vec<String>, String> {
    let cases: [(&str, Case<B>); 5] = [
        ("create when absent", create_when_absent),
        ("conditional uploads", conditional_uploads),
        ("exact bytes and metadata", exact_bytes),
        ("list", list_matches),
        ("tombstones", tombstones),
    ];
    let run = std::process::id();
    let mut notes = Vec::new();
    for (n, (name, case)) in cases.into_iter().enumerate() {
        let game = format!("conformance-{run}-{n}");
        let (mut a, mut b) = make(&game);
        let result = case(&mut a, &mut b, &game, &mut notes);
        cleanup(&game);
        result.map_err(|why| format!("{name}: {why}"))?;
    }
    Ok(notes)
}

fn meta(bytes: &[u8], tick: u32) -> SlotMeta {
    let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    });
    SlotMeta {
        content_hash: format!("{hash:016x}"),
        saved_at_ms: 1_765_000_000_000 + u64::from(tick),
        tick,
        size: bytes.len() as u64,
        tombstone: false,
    }
}

fn tomb() -> (Vec<u8>, SlotMeta) {
    let bytes = br#"{"format":"linterna-tombstone"}"#.to_vec();
    let meta = SlotMeta {
        tombstone: true,
        tick: 0,
        ..meta(&bytes, 0)
    };
    (bytes, meta)
}

fn put(
    b: &mut impl CloudBackend,
    game: &str,
    slot: &str,
    bytes: &[u8],
    tick: u32,
    expect: &Expect,
) -> Result<RemoteSlot, String> {
    b.upload(game, slot, bytes, &meta(bytes, tick), expect)
        .map_err(|e| format!("uploading {slot}: {e}"))
}

fn ensure(ok: bool, why: impl FnOnce() -> String) -> Result<(), String> {
    if ok { Ok(()) } else { Err(why()) }
}

fn conflict(
    result: Result<RemoteSlot, CloudError>,
    current: Option<&RemoteSlot>,
) -> Result<(), String> {
    match result {
        Err(CloudError::Conflict { current: found }) => ensure(found.as_ref() == current, || {
            format!("the conflict named {found:?}, not the current {current:?}")
        }),
        other => Err(format!("expected a conflict, got {other:?}")),
    }
}

fn create_when_absent<B: CloudBackend>(
    a: &mut B,
    b: &mut B,
    game: &str,
    _: &mut Vec<String>,
) -> Result<(), String> {
    ensure(
        b.download(game, "s").map_err(|e| e.to_string())?.is_none(),
        || "a new game is not empty".into(),
    )?;
    let made = put(a, game, "s", b"first", 1, &Expect::Absent)?;
    ensure(made.slot == "s" && made.meta == meta(b"first", 1), || {
        format!("the upload returned {made:?}")
    })?;
    let seen = b.download(game, "s").map_err(|e| e.to_string())?;
    ensure(seen == Some((made, b"first".to_vec())), || {
        format!("the other device downloads {seen:?}")
    })
}

fn conditional_uploads<B: CloudBackend>(
    a: &mut B,
    b: &mut B,
    game: &str,
    notes: &mut Vec<String>,
) -> Result<(), String> {
    if !a.capabilities().conditional_writes {
        notes.push("conditional uploads: skipped, no conditional writes".into());
        return Ok(());
    }
    let first = put(a, game, "s", b"one", 1, &Expect::Absent)?;
    conflict(
        b.upload(game, "s", b"two", &meta(b"two", 2), &Expect::Absent),
        Some(&first),
    )?;
    let second = put(
        b,
        game,
        "s",
        b"two",
        2,
        &Expect::Version(first.version.clone()),
    )?;
    ensure(second.version != first.version, || {
        "a write kept its version".into()
    })?;
    conflict(
        a.upload(
            game,
            "s",
            b"three",
            &meta(b"three", 3),
            &Expect::Version(first.version),
        ),
        Some(&second),
    )?;
    let held = a
        .download(game, "s")
        .map_err(|e| e.to_string())?
        .map(|(_, bytes)| bytes);
    ensure(held.as_deref() == Some(b"two"), || {
        format!("a refused upload changed the slot to {held:?}")
    })
}

fn exact_bytes<B: CloudBackend>(
    a: &mut B,
    b: &mut B,
    game: &str,
    _: &mut Vec<String>,
) -> Result<(), String> {
    let bytes: Vec<u8> = (0..=255u8).chain([b'\n', b'\r', 0, 0]).collect();
    let made = put(a, game, "bytes", &bytes, 77, &Expect::Absent)?;
    let seen = b.download(game, "bytes").map_err(|e| e.to_string())?;
    ensure(seen == Some((made, bytes)), || {
        "the bytes or metadata changed on the way".into()
    })
}

fn list_matches<B: CloudBackend>(
    a: &mut B,
    b: &mut B,
    game: &str,
    _: &mut Vec<String>,
) -> Result<(), String> {
    let mut made = Vec::new();
    for slot in ["auto", "quick", "slot-1"] {
        made.push(put(a, game, slot, slot.as_bytes(), 5, &Expect::Absent)?);
    }
    let mut listed = b.list(game).map_err(|e| e.to_string())?;
    listed.sort_by(|x, y| x.slot.cmp(&y.slot));
    ensure(listed == made, || {
        format!("listed {listed:?}, stored {made:?}")
    })
}

fn tombstones<B: CloudBackend>(
    a: &mut B,
    b: &mut B,
    game: &str,
    _: &mut Vec<String>,
) -> Result<(), String> {
    let save = put(a, game, "s", b"save", 1, &Expect::Absent)?;
    ensure(b.remove(game, "s", &save.version).is_err(), || {
        "remove took away a live save".into()
    })?;
    let (bytes, dead_meta) = tomb();
    if a.capabilities().conditional_writes {
        let stale = Expect::Version(Version("conformance-stale".into()));
        conflict(b.upload(game, "s", &bytes, &dead_meta, &stale), Some(&save))?;
    }
    let dead = b
        .upload(
            game,
            "s",
            &bytes,
            &dead_meta,
            &Expect::Version(save.version.clone()),
        )
        .map_err(|e| format!("uploading a tombstone: {e}"))?;
    ensure(dead.meta.tombstone, || "the tombstone lost its mark".into())?;
    if a.capabilities().conditional_writes {
        ensure(a.remove(game, "s", &save.version).is_err(), || {
            "remove took a stale version".into()
        })?;
    }
    a.remove(game, "s", &dead.version)
        .map_err(|e| format!("removing the tombstone: {e}"))?;
    let left = b.download(game, "s").map_err(|e| e.to_string())?;
    ensure(left.is_none(), || {
        format!("the removed tombstone is still there: {left:?}")
    })
}
