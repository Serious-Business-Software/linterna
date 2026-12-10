//! Knockabout's stages, HUD and effects: each stage has three layers whose middle one is the ambient loop from the
//! artist's Aseprite file, the HUD slices match the artist's `hud.json`, and every brawler has a portrait, a line
//! for the select screen and stats that make it feel the way the design describes.

use samples::brawl::roster::{Brawler, Stage, dust, hud, spark};

#[test]
fn every_brawler_has_a_portrait_a_tagline_and_ratings() {
    let portraits: Vec<_> = Brawler::ALL.iter().map(|b| b.portrait()).collect();
    for (n, p) in portraits.iter().enumerate() {
        assert!(!portraits[..n].contains(p), "{n}");
        assert_ne!(*p, Brawler::ALL[n].sprite());
    }
    for b in Brawler::ALL {
        assert!(b.tagline().ends_with('.'), "{b:?}");
        assert!(b.ratings().iter().all(|r| (1..=5).contains(r)));
    }
    assert_eq!(Brawler::Pip.ratings()[1], 5, "Pip is the fastest");
}

#[test]
fn the_brawlers_feel_different() {
    let [rook, pip, ember, clank] = Brawler::ALL.map(|b| b.stats());
    assert!(rook.walk < ember.walk && ember.walk < pip.walk);
    assert!(rook.heavy_damage > ember.heavy_damage && ember.heavy_damage > pip.heavy_damage);
    assert!(rook.knock_taken < pip.knock_taken);
    assert!(
        rook.jab_tempo > 100 && pip.jab_tempo < 100,
        "Rook slow, Pip quick"
    );
    assert!(clank.clockwork && !ember.clockwork);
    assert!(
        clank.jab_tempo < 100 && clank.heavy_tempo > 100,
        "an odd rhythm"
    );
}

#[test]
fn the_stages_have_three_layers_and_an_ambient_loop() {
    for stage in Stage::ALL {
        let [back, mid, floor] = stage.layers();
        assert!(back != mid && mid != floor);
        let ambient = stage.ambient();
        assert_eq!(ambient.frames().len(), 4, "{stage:?}");
        assert!(ambient.frames().iter().all(|f| f.sprite == mid));
    }
    assert_eq!(spark().frames().len(), 5);
    assert_eq!(dust().frames().len(), 4);
}

#[test]
fn the_hud_slices_match_the_artists_file() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/brawl/ui/hud.json");
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let slices = json["meta"]["slices"].as_array().unwrap();
    let find = |name: &str| -> [u16; 4] {
        let s = slices.iter().find(|s| s["name"] == name).unwrap();
        let b = &s["keys"][0]["bounds"];
        ["x", "y", "w", "h"].map(|k| b[k].as_u64().unwrap() as u16)
    };
    assert_eq!(find("health_left"), hud::HEALTH_LEFT);
    assert_eq!(find("health_right"), hud::HEALTH_RIGHT);
    assert_eq!(find("fill_left"), hud::FILL_LEFT);
    assert_eq!(find("fill_right"), hud::FILL_RIGHT);
    assert_eq!(find("pip_left_won"), hud::PIP_LEFT_WON);
    assert_eq!(find("pip_left_empty"), hud::PIP_LEFT_EMPTY);
    assert_eq!(find("pip_right_won"), hud::PIP_RIGHT_WON);
    assert_eq!(find("pip_right_empty"), hud::PIP_RIGHT_EMPTY);
    assert_eq!(find("vs"), hud::VS);
}
