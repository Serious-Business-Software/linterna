//! Hot reload of images and sounds (QW2-3a): an `AssetWatch` on a game's crate folder reports its packed atlas
//! pages (`packed/page-N.png`) and the sound files its audio config names, once per change, after a first poll that
//! only records what the files hold.

use runtime::asset_watch::{AssetEvent, AssetWatch};
use std::path::PathBuf;

fn folder(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("packed")).unwrap();
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    dir
}

fn sounds() -> Vec<(String, String)> {
    vec![
        ("hit".to_string(), "assets/hit.wav".to_string()),
        ("music".to_string(), "assets/music.ogg".to_string()),
    ]
}

#[test]
fn edits_after_the_first_poll_report_once_each() {
    let dir = folder("asset-watch-edits");
    std::fs::write(dir.join("packed/page-0.png"), b"page zero").unwrap();
    std::fs::write(dir.join("packed/page-1.png"), b"page one").unwrap();
    std::fs::write(dir.join("assets/hit.wav"), b"hit").unwrap();
    let mut watch = AssetWatch::new(dir.clone(), sounds());
    assert_eq!(watch.dir(), dir.as_path());
    assert_eq!(watch.poll(), vec![], "the first poll only records");
    assert_eq!(watch.poll(), vec![], "nothing changed");

    std::fs::write(dir.join("packed/page-1.png"), b"page one, redrawn").unwrap();
    assert_eq!(
        watch.poll(),
        vec![AssetEvent::Pages(vec![
            b"page zero".to_vec(),
            b"page one, redrawn".to_vec()
        ])],
        "a changed page reports every page, in order"
    );
    assert_eq!(watch.poll(), vec![]);

    std::fs::write(dir.join("assets/hit.wav"), b"hit, louder").unwrap();
    std::fs::write(dir.join("assets/music.ogg"), b"a new track").unwrap();
    assert_eq!(
        watch.poll(),
        vec![
            AssetEvent::Sound {
                name: "hit".into(),
                bytes: b"hit, louder".to_vec()
            },
            AssetEvent::Sound {
                name: "music".into(),
                bytes: b"a new track".to_vec()
            },
        ],
        "a sound that appears counts as a change, sounds report in name order"
    );
    assert_eq!(watch.poll(), vec![]);
}

#[test]
fn a_missing_page_or_sound_is_reported_and_its_return_reloads() {
    let dir = folder("asset-watch-missing");
    std::fs::write(dir.join("packed/page-0.png"), b"page zero").unwrap();
    std::fs::write(dir.join("assets/hit.wav"), b"hit").unwrap();
    let mut watch = AssetWatch::new(dir.clone(), sounds());
    watch.poll();

    std::fs::remove_file(dir.join("packed/page-0.png")).unwrap();
    std::fs::remove_file(dir.join("assets/hit.wav")).unwrap();
    let events = watch.poll();
    assert_eq!(events.len(), 2, "{events:?}");
    assert!(
        matches!(&events[0], AssetEvent::PagesUnreadable(m) if m.contains("page-0.png")),
        "{events:?}"
    );
    assert!(
        matches!(&events[1], AssetEvent::SoundUnreadable { name, message } if name == "hit" && message.contains("hit.wav")),
        "{events:?}"
    );
    assert_eq!(watch.poll(), vec![], "reported once");

    std::fs::write(dir.join("packed/page-0.png"), b"page zero again").unwrap();
    assert_eq!(
        watch.poll(),
        vec![AssetEvent::Pages(vec![b"page zero again".to_vec()])]
    );
}

#[test]
fn a_folder_without_packed_pages_watches_only_sounds() {
    let dir = folder("asset-watch-no-pages");
    std::fs::remove_dir_all(dir.join("packed")).unwrap();
    let mut watch = AssetWatch::new(dir.clone(), Vec::new());
    assert_eq!(watch.poll(), vec![]);
    std::fs::create_dir_all(dir.join("packed")).unwrap();
    std::fs::write(dir.join("packed/page-0.png"), b"late page").unwrap();
    assert_eq!(
        watch.poll(),
        vec![],
        "pages are counted at the first poll; a new atlas needs a rebuild"
    );
}
