//! The HTTP backend passes the conformance suite against a server speaking the protocol, keeps its token out of
//! its id and its debug output, and turns the server's answers into the errors sync acts on.

mod support;

use cloud_http::{Credentials, HttpBackend};
use cloud_saves::conformance::check;
use cloud_saves::{CloudBackend, CloudError, Expect, SlotMeta, sync};
use game::save::{MemoryStore, SaveStore, SharedStore};
use support::hiker::save_at;
use support::{FakeServer, TOKEN};

fn creds(token: &str) -> Credentials {
    Credentials {
        player: "p1".into(),
        device: "d1".into(),
        token: token.into(),
    }
}

fn device(server: &FakeServer) -> HttpBackend {
    HttpBackend::connect(&server.url, creds(TOKEN)).unwrap()
}

#[test]
fn a_protocol_server_conforms() {
    let server = FakeServer::start(Some(4096), Some(3));
    let notes = check(|_| (device(&server), device(&server)), |_| {}).unwrap();
    assert!(
        notes
            .iter()
            .all(|n| !n.contains("skipped") && !n.contains("no ")),
        "{notes:?}"
    );
    let backend = device(&server);
    assert_eq!(backend.capabilities().max_bytes, Some(4096));
    assert_eq!(backend.capabilities().max_slots, Some(3));
}

#[test]
fn the_token_stays_secret() {
    let server = FakeServer::start(None, None);
    let backend = HttpBackend::connect(&format!("{}/", server.url), creds(TOKEN)).unwrap();
    assert_eq!(backend.id(), format!("http:{}/players/p1", server.url));
    assert!(!format!("{:?}", backend.credentials()).contains(TOKEN));
}

#[test]
fn answers_become_the_errors_sync_acts_on() {
    let server = FakeServer::start(None, None);
    assert!(matches!(
        HttpBackend::connect(&server.url, creds("wrong")),
        Err(CloudError::Unauthorized)
    ));
    let mut backend = device(&server);
    server.state.lock().unwrap().fail_with = Some(503);
    assert!(matches!(
        backend.list("hiker"),
        Err(CloudError::Unavailable(_))
    ));
    server.state.lock().unwrap().fail_with = Some(429);
    assert!(matches!(
        backend.download("hiker", "quick"),
        Err(CloudError::Unavailable(_))
    ));
    server.state.lock().unwrap().fail_with = None;
    assert!(matches!(backend.list("../etc"), Err(CloudError::Other(_))));
    let meta = SlotMeta {
        content_hash: "0".repeat(16),
        saved_at_ms: 1,
        tick: 1,
        size: 1,
        tombstone: false,
    };
    assert!(matches!(
        backend.upload("hiker", "a b", b"x", &meta, &Expect::Absent),
        Err(CloudError::Other(_))
    ));

    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let gone = format!("http://{}", closed.local_addr().unwrap());
    drop(closed);
    assert!(matches!(
        HttpBackend::connect(&gone, creds(TOKEN)),
        Err(CloudError::Unavailable(_))
    ));
}

#[test]
fn two_devices_sync_through_a_server() {
    let server = FakeServer::start(None, None);
    let (phone, laptop) = (
        SharedStore::new(MemoryStore::default()),
        SharedStore::new(MemoryStore::default()),
    );
    let text = save_at(12, 5);
    phone.clone().write("quick", &text).unwrap();
    assert_eq!(
        sync("hiker", &phone, &mut device(&server), 1).uploaded,
        ["quick"]
    );
    assert_eq!(
        sync("hiker", &laptop, &mut device(&server), 2).downloaded,
        ["quick"]
    );
    assert_eq!(laptop.read("quick").unwrap(), Some(text));
}
