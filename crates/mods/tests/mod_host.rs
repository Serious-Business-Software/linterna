//! MD-10a2: a `ModHost` holds each mod's identity, store, fault and fuel record, serializes, and hashes everything
//! but fault reasons, and nothing at all when it has no mods (mods and runtime content contract, rules 20 and 21).

use content::{ContentSet, Limits, Pack, PackHash};
use game::StateHasher;
use mods::{FaultKind, ModApi, ModHost};

const GOOD: &str = r#"(module (func (export "on_tick")))"#;
const BAD: &str = r#"(module (import "env" "fd_write" (func)))"#;

fn api() -> ModApi {
    ModApi::new(1).hook("on_tick", &[], false, "")
}

fn content() -> (ContentSet, Vec<Vec<u8>>) {
    let bytes = vec![wat::parse_str(GOOD).unwrap(), wat::parse_str(BAD).unwrap()];
    let manifest = r#"{"format":1,"id":"pk","version":"1.0.0","game":"g","title":"T","mods":[
      {"name":"good","module":"a.wasm","api":1},{"name":"bad","module":"b.wasm","api":1}]}"#;
    let files = vec![
        ("a.wasm".to_string(), bytes[0].clone()),
        ("b.wasm".to_string(), bytes[1].clone()),
    ];
    let pack = Pack::from_files("pk", manifest.as_bytes(), files, &Limits::DEFAULT).unwrap();
    (
        ContentSet::new("g", vec![pack], &Limits::DEFAULT).unwrap(),
        bytes,
    )
}

fn hash(host: &ModHost) -> String {
    let mut h = StateHasher::new();
    h.write(host);
    h.finish().to_hex()
}

#[test]
fn a_host_names_its_mods_and_starts_bad_ones_faulted() {
    let (content, bytes) = content();
    let host = ModHost::new(&api(), &content);
    let slots = host.slots();
    assert_eq!(slots.len(), 2);
    assert_eq!(
        (slots[0].pack.as_str(), slots[0].name.as_str()),
        ("pk", "good")
    );
    assert_eq!(slots[1].module_hash, PackHash::of(&bytes[1]).to_hex());
    assert_eq!(host.fault(0), None);
    let fault = host.fault(1).unwrap();
    assert_eq!((fault.tick, fault.kind), (0, FaultKind::Invalid));
    assert!(
        fault.reason.contains("imports env.fd_write"),
        "{}",
        fault.reason
    );
    assert!(host.store(0).unwrap().is_empty());
    assert_eq!(host.fuel(1), Some((0, 0)));
    assert_eq!(
        (host.fault(2), host.store(2), host.fuel(2)),
        (None, None, None)
    );
}

#[test]
fn a_host_round_trips_and_hashes_without_reasons() {
    let (content, _) = content();
    let host = ModHost::new(&api(), &content);
    let json = serde_json::to_value(&host).unwrap();
    let back: ModHost = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(back, host);
    let mut reworded = json;
    reworded["slots"][1]["fault"]["reason"] = "another wording".into();
    let reworded: ModHost = serde_json::from_value(reworded).unwrap();
    assert_ne!(reworded, host);
    assert_eq!(hash(&reworded), hash(&host), "fault reasons are not hashed");
    assert_ne!(hash(&host), hash(&ModHost::none()));
}

#[test]
fn an_empty_host_hashes_nothing() {
    assert_eq!(hash(&ModHost::none()), StateHasher::new().finish().to_hex());
    assert_eq!(
        hash(&ModHost::new(&api(), &ContentSet::empty())),
        StateHasher::new().finish().to_hex()
    );
}
