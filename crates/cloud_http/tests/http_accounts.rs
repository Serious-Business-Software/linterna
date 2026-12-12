//! A first device registers, shows a link code that a second device joins with, and both sync the same player's
//! saves; credentials stay in a reserved local slot, a game signed in earlier picks them up offline, signing out
//! forgets and revokes them, and the token only ever travels over HTTPS or to this machine.

mod support;

use cloud_http::{AUTH_SLOT, Credentials, HttpBackend};
use cloud_saves::{CloudBackend, CloudError, sync};
use game::save::{MemoryStore, SaveStore, SharedStore};
use support::FakeServer;
use support::hiker::save_at;

#[test]
fn a_second_device_joins_with_a_code() {
    let server = FakeServer::start(None, None);
    let (phone, laptop) = (
        SharedStore::new(MemoryStore::default()),
        SharedStore::new(MemoryStore::default()),
    );
    let mut first = HttpBackend::register(&server.url, &mut phone.clone()).unwrap();
    assert!(phone.read(AUTH_SLOT).unwrap().is_some());
    let code = first.link_code().unwrap();
    assert_eq!(
        (code.code.as_str(), code.expires_at_ms),
        ("KQ7-29F", 600_000)
    );
    assert!(matches!(
        HttpBackend::join(&server.url, "WRONG", &mut laptop.clone()),
        Err(CloudError::Unauthorized)
    ));
    let mut second = HttpBackend::join(&server.url, " KQ7-29F ", &mut laptop.clone()).unwrap();
    assert_eq!(first.id(), second.id());
    assert_ne!(first.credentials().device, second.credentials().device);

    phone.clone().write("quick", &save_at(8, 3)).unwrap();
    assert_eq!(sync("hiker", &phone, &mut first, 1).uploaded, ["quick"]);
    assert_eq!(sync("hiker", &laptop, &mut second, 2).downloaded, ["quick"]);
    assert!(
        !sync("hiker", &laptop, &mut second, 3)
            .uploaded
            .contains(&AUTH_SLOT.to_string())
    );
}

#[test]
fn a_saved_sign_in_works_offline_and_signing_out_forgets_it() {
    let server = FakeServer::start(Some(1000), None);
    let mut store = MemoryStore::default();
    assert!(HttpBackend::signed_in(&store).unwrap().is_none());
    let device = HttpBackend::register(&server.url, &mut store)
        .unwrap()
        .credentials()
        .device
        .clone();

    server.state.lock().unwrap().fail_with = Some(503);
    let again = HttpBackend::signed_in(&store).unwrap().unwrap();
    assert_eq!(again.capabilities().max_bytes, None, "no request yet");
    server.state.lock().unwrap().fail_with = None;
    let mut again = HttpBackend::signed_in(&store).unwrap().unwrap();
    again.list("hiker").unwrap();
    assert_eq!(
        again.capabilities().max_bytes,
        Some(1000),
        "read with the first listing"
    );

    again.sign_out(&mut store).unwrap();
    assert!(store.read(AUTH_SLOT).unwrap().is_none());
    assert_eq!(server.state.lock().unwrap().revoked, [device]);

    store.write(AUTH_SLOT, "not json").unwrap();
    assert!(matches!(
        HttpBackend::signed_in(&store),
        Err(CloudError::Other(_))
    ));
}

#[test]
fn the_token_only_travels_over_https_or_to_this_machine() {
    let creds = || Credentials {
        player: "p".into(),
        device: "d".into(),
        token: "t".into(),
    };
    for url in [
        "http://saves.example.com",
        "http://localhost.example.com",
        "http://localhost:80@example.com",
        "http://[2001:db8::1]:8080",
        "ftp://127.0.0.1",
    ] {
        let refused = HttpBackend::connect(url, creds());
        assert!(
            matches!(&refused, Err(CloudError::Other(why)) if why.contains("https")),
            "{url}: {:?}",
            refused.err()
        );
    }
    for url in [
        "https://127.0.0.1:9",
        "http://127.0.0.1:9",
        "http://localhost:9",
        "http://[::1]:9",
    ] {
        let attempt = HttpBackend::connect(url, creds());
        assert!(
            matches!(attempt, Err(CloudError::Unavailable(_))),
            "{url}: {:?}",
            attempt.err()
        );
    }
}
