//! Saved tools and preferences (contract rules 1, 18, 21 and 24a): names that are no path, and nothing read or written
//! outside the folder.

mod shelf_rig;

use serde_json::json;
use shelf_rig::{Dir, tool};
use tools::{NumberStyle, Prefs, Shelf, ToolsError};

#[test]
fn a_saved_tool_reads_back_and_lists_by_game() {
    let dir = Dir::new();
    let shelf = Shelf::new(&dir.0);
    assert_eq!(shelf.list(None).unwrap(), []);
    shelf.save("speed", &tool("Speed", "pong")).unwrap();
    shelf.save("jump", &tool("Jump", "platformer")).unwrap();
    shelf.save("ball", &tool("Ball", "pong")).unwrap();
    dir.write("tools/broken.tool.json", "{");
    dir.write("tools/notes.txt", "mine");
    assert_eq!(shelf.load("jump").unwrap(), tool("Jump", "platformer"));
    let listed = |game| -> Vec<(String, String)> {
        let list = shelf.list(game).unwrap();
        list.into_iter().map(|l| (l.name, l.title)).collect()
    };
    let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
    let pong = [pair("ball", "Ball"), pair("speed", "Speed")];
    assert_eq!(listed(Some("pong")), pong);
    assert_eq!(listed(None).len(), 3);
    shelf.delete("ball").unwrap();
    assert_eq!(listed(Some("pong")), pong[1..]);
    let gone = ToolsError::NoTool("ball".into());
    assert_eq!(shelf.delete("ball"), Err(gone.clone()));
    assert_eq!(shelf.load("ball"), Err(gone));
    // No temporary file stays.
    let left = [
        "broken.tool.json",
        "jump.tool.json",
        "notes.txt",
        "speed.tool.json",
    ];
    assert_eq!(dir.names("tools"), left);
}

#[test]
fn a_name_with_a_path_in_it_reaches_no_file() {
    let dir = Dir::new();
    dir.write("secret.tool.json", &tool("Secret", "pong").to_json());
    let shelf = Shelf::new(&dir.path("game"));
    for name in ["../secret", "../../secret", "/tmp/x", "a/b", "a.b", "", "A"] {
        let refused = |e: ToolsError| assert!(e.to_string().starts_with("name: "), "{name}: {e}");
        refused(shelf.load(name).unwrap_err());
        refused(shelf.save(name, &tool("X", "pong")).unwrap_err());
        refused(shelf.delete(name).unwrap_err());
    }
    assert_eq!(dir.names(""), ["secret.tool.json"]);
}

#[test]
fn a_tool_over_the_size_limit_is_refused_unread() {
    let dir = Dir::new();
    let path = dir.path("tools/big.tool.json");
    dir.write("tools/big.tool.json", "");
    // A gigabyte with nothing in it: reading it whole would show.
    let file = std::fs::File::options().write(true).open(path).unwrap();
    file.set_len(1 << 30).unwrap();
    let error = Shelf::new(&dir.0).load("big").unwrap_err().to_string();
    assert!(error.contains("over 16384 bytes"), "{error}");
}

#[cfg(unix)]
#[test]
fn links_are_not_followed() {
    use std::os::unix::fs::symlink;
    let (dir, out) = (Dir::new(), Dir::new());
    out.write("real.tool.json", &tool("Out", "pong").to_json());
    dir.write("game/tools/own.tool.json", &tool("Own", "pong").to_json());
    let shelf = Shelf::new(&dir.path("game"));
    let link = dir.path("game/tools/link.tool.json");
    symlink(out.path("real.tool.json"), &link).unwrap();
    let error = shelf.load("link").unwrap_err().to_string();
    assert!(error.contains("not a plain file"), "{error}");
    assert_eq!(shelf.list(None).unwrap().len(), 1);
    // Saving puts a file in the link's place and leaves what it pointed to.
    shelf.save("link", &tool("New", "pong")).unwrap();
    assert!(out.text("real.tool.json").contains("Out"));
    assert_eq!(shelf.load("link").unwrap().title, "New");

    // Nor is a linked tools folder.
    std::fs::create_dir(dir.path("other")).unwrap();
    symlink(&out.0, dir.path("other/tools")).unwrap();
    let shelf = Shelf::new(&dir.path("other"));
    let refused = |e: ToolsError| assert!(e.to_string().contains("not a plain folder"), "{e}");
    refused(shelf.load("real").unwrap_err());
    refused(shelf.save("new", &tool("New", "pong")).unwrap_err());
    refused(shelf.list(None).unwrap_err());
    assert_eq!(out.names(""), ["real.tool.json"]);
}

#[test]
fn preferences_merge_the_fields_given() {
    let dir = Dir::new();
    let shelf = Shelf::new(&dir.0);
    assert_eq!(shelf.prefs().unwrap(), Prefs::default());
    let set = shelf.set_prefs(&json!({"side": "left", "width": 300}));
    assert_eq!(set.unwrap().width, 300);
    let set = shelf.set_prefs(&json!({"number_style": "stepper", "width": null}));
    let prefs = shelf.prefs().unwrap();
    assert_eq!(set.unwrap(), prefs);
    assert_eq!(prefs.number_style, NumberStyle::Stepper);
    assert_eq!((prefs.side, prefs.width), (tools::Side::Left, 360));
    // Only what was asked for is in the file, and a bad field changes nothing.
    let text = dir.text("tools/prefs.json");
    assert!(!text.contains("text_scale"), "{text}");
    for (bad, field) in [
        (json!({"width": 10}), "width"),
        (json!({"colour": 1}), "colour"),
        (json!([1]), "prefs"),
    ] {
        let error = shelf.set_prefs(&bad).unwrap_err().to_string();
        assert!(error.starts_with(field), "{error}");
    }
    assert_eq!(dir.text("tools/prefs.json"), text);
}

#[cfg(unix)]
#[test]
fn watched_preferences_are_a_plain_file_too() {
    let (dir, out) = (Dir::new(), Dir::new());
    out.write("prefs.json", r#"{"width": 300}"#);
    std::fs::create_dir(dir.path("tools")).unwrap();
    std::os::unix::fs::symlink(out.path("prefs.json"), dir.path("tools/prefs.json")).unwrap();
    let mut watch = tools::PrefsWatch::new(&dir.0);
    let error = watch.poll().unwrap().unwrap_err().to_string();
    assert!(error.contains("not a plain file"), "{error}");
    assert!(watch.poll().is_none(), "reported once");
    assert_eq!(watch.prefs(), &Prefs::default());
}
