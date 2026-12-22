//! VP-41: a web release has the game's clips in `videos/` beside its page.

use build_web::stage_videos;
use builders::conformance;
use std::sync::atomic::{AtomicU32, Ordering};

#[test]
fn clips_are_copied_into_the_site() {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "build-web-videos-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let game = conformance::sample_game(&dir).unwrap();
    let site = dir.join("site");
    stage_videos(&game, &site).unwrap();
    assert!(
        !site.join("videos").exists(),
        "a game without clips has none"
    );
    std::fs::create_dir_all(game.dir.join("videos")).unwrap();
    std::fs::write(game.dir.join("videos/a.ogv"), "clip").unwrap();
    let manifest = r#"{"images": {}, "videos": {"a": {"path": "a.ogv", "license": "CC0-1.0", "attribution": "x"}}}"#;
    std::fs::write(game.dir.join("assets.json"), manifest).unwrap();
    stage_videos(&game, &site).unwrap();
    assert_eq!(
        std::fs::read_to_string(site.join("videos/a.ogv")).unwrap(),
        "clip"
    );
    std::fs::remove_dir_all(dir).unwrap();
}
