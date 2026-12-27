//! Which servers a store may talk to: the player's token and the pages it opens must not go astray.

use std::time::Duration;
use store_http::HttpStoreConfig;

fn accepts(url: &str) -> bool {
    HttpStoreConfig::new(url, "garden").checked().is_ok()
}

#[test]
fn a_store_is_reached_over_https() {
    for url in [
        "https://store.example.com",
        "https://store.example.com:8443/shop",
        "https://203.0.113.9",
        "https://[2001:db8::1]/",
    ] {
        assert!(accepts(url), "{url}");
    }
}

#[test]
fn plain_http_reaches_only_this_machine() {
    for url in [
        "http://127.0.0.1",
        "http://127.0.0.1:8787/",
        "http://localhost:8787",
        "http://[::1]:8787",
    ] {
        assert!(accepts(url), "{url}");
    }
    for url in [
        "http://store.example.com",
        "http://192.168.1.4",
        "http://127.0.0.2",
        "http://0.0.0.0",
        "http://localhost.example.com",
        "http://127.0.0.1.example.com",
        "http://127.0.0.1@evil.example",
        "http://localhost:80@evil.example",
        "http://localhost:@evil.example/",
        "http://[::1]@evil.example",
        "http://[::1].evil.example",
        "http://localhost\\@evil.example",
        "http://evil.example/localhost",
        "http://evil.example#localhost",
        "http://LOCALHOST.evil.example",
    ] {
        assert!(!accepts(url), "{url}");
    }
}

#[test]
fn an_address_with_a_user_part_or_none_at_all_is_refused() {
    for url in [
        "",
        "store.example.com",
        "ftp://store.example.com",
        "file:///etc/passwd",
        "https://",
        "https:///shop",
        "https://:443",
        "https://store.example.com:shop",
        "https://player:secret@store.example.com",
        "https://store.example.com@evil.example",
        "https://store.example.com?shop=1",
        "https://store.example.com#shop",
        "https://store.example.com/a b",
        "https://store.example.com/\r\nHost: evil.example",
        "https://store.example.com/\"",
    ] {
        assert!(!accepts(url), "{url:?}");
    }
}

#[test]
fn a_game_name_a_token_and_a_timeout_are_checked() {
    let config = HttpStoreConfig::new("https://store.example.com///", "garden-1_a");
    assert_eq!(
        config.clone().checked().unwrap().url,
        "https://store.example.com"
    );
    for game in ["", "../players", "a b", "garden?x=1", &"g".repeat(65)] {
        let config = HttpStoreConfig::new("https://store.example.com", game);
        assert!(config.checked().is_err(), "{game:?}");
    }
    for token in ["", "two words", "line\r\nbreak"] {
        let token = Some(token.to_owned());
        let config = HttpStoreConfig {
            token,
            ..config.clone()
        };
        assert!(config.checked().is_err());
    }
    let timeout = Duration::ZERO;
    assert!(HttpStoreConfig { timeout, ..config }.checked().is_err());
}

#[test]
fn the_token_is_never_printed() {
    let token = Some("very-secret".to_owned());
    let config = HttpStoreConfig {
        token,
        ..HttpStoreConfig::new("https://store.example.com", "garden")
    };
    let printed = format!("{config:?}");
    assert!(
        printed.contains("store.example.com") && !printed.contains("very-secret"),
        "{printed}"
    );
}
