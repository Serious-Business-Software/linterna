//! Multi-format Linux release packaging (`tar.gz`, `deb`, `appimage`, `flatpak`), with pretend tools.

use build_linux::deb::PNG_MAGIC;
use build_linux::{Linux, Tools};
use builders::{Builder, GameInfo, Signing, conformance};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

fn sample_game(label: &str, settings: &str) -> GameInfo {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "build-linux-formats-{label}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let game = conformance::sample_game(&dir).unwrap();
    if !settings.is_empty() {
        let manifest = game.dir.join("Cargo.toml");
        let mut text = std::fs::read_to_string(&manifest).unwrap();
        text += "\n[package.metadata.linterna]\n";
        text += settings;
        std::fs::write(&manifest, text).unwrap();
    }
    GameInfo::load(&dir, "coin_rush").unwrap()
}

fn write_script(dir: &Path, name: &str, body: &str) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, body).unwrap();
    let status = Command::new("chmod").arg("+x").arg(&path).status().unwrap();
    assert!(status.success(), "chmod +x failed");
    path
}

fn has_target(_: &Path, _: &str) -> bool {
    true
}

fn sample_png() -> Vec<u8> {
    let mut bytes = PNG_MAGIC.to_vec();
    bytes.extend_from_slice(b"\0\0\0\rIHDR-mock-icon");
    bytes
}

fn mock_native_tools(tools_dir: &Path) -> Tools {
    let mock_pc = write_script(tools_dir, "pkg-config", "#!/bin/sh\nexit 0\n");
    let mock_cargo = write_script(
        tools_dir,
        "cargo",
        r#"#!/bin/sh
set -eu
bin="$PWD/target/x86_64-unknown-linux-gnu/release/coin_rush"
mkdir -p "$(dirname "$bin")"
printf '\177ELF-MULTI-FMT' > "$bin"
printf '{"reason":"compiler-artifact","target":{"name":"coin_rush","kind":["bin"]},"executable":"%s"}\n' "$bin"
"#,
    );
    Tools {
        host_os: "linux",
        host_arch: "x86_64",
        cargo: mock_cargo,
        zig: PathBuf::from("/nonexistent/zig"),
        cargo_zigbuild: PathBuf::from("/nonexistent/cargo-zigbuild"),
        pkg_config: Some(mock_pc),
        target_installed: Some(has_target),
    }
}

fn read_tar_gz(path: &Path) -> BTreeMap<String, (u32, Vec<u8>)> {
    let gz = std::fs::read(path).unwrap();
    let tar = miniz_oxide::inflate::decompress_to_vec(&gz[10..gz.len() - 8]).unwrap();
    let mut entries = BTreeMap::new();
    let mut offset = 0;
    while offset + 512 <= tar.len() {
        let header = &tar[offset..offset + 512];
        if header.iter().all(|&b| b == 0) {
            break;
        }
        let cstr = |s: &[u8]| {
            let end = s.iter().position(|&b| b == 0).unwrap_or(s.len());
            std::str::from_utf8(&s[..end]).unwrap().to_string()
        };
        let oct = |s: &[u8]| {
            let end = s
                .iter()
                .position(|&b| b == 0 || b == b' ')
                .unwrap_or(s.len());
            u64::from_str_radix(std::str::from_utf8(&s[..end]).unwrap().trim(), 8).unwrap()
        };
        let name = cstr(&header[0..100]);
        let prefix = cstr(&header[345..500]);
        let full = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        let mode = oct(&header[100..108]) as u32;
        let size = oct(&header[124..136]) as usize;
        offset += 512;
        let bytes = tar[offset..offset + size].to_vec();
        offset += (size + 511) & !511;
        entries.insert(full, (mode, bytes));
    }
    entries
}

fn add_video_and_icon(game: &GameInfo) {
    std::fs::create_dir_all(game.dir.join("videos")).unwrap();
    std::fs::write(game.dir.join("videos/intro.ogv"), b"OGV-INTRO").unwrap();
    let assets = r#"{
        "images": {},
        "videos": {
            "intro": {"path": "intro.ogv", "license": "CC0-1.0", "attribution": "a"}
        }
    }"#;
    std::fs::write(game.dir.join("assets.json"), assets).unwrap();
    std::fs::create_dir_all(game.dir.join("assets")).unwrap();
    std::fs::write(game.dir.join("assets/icon.png"), sample_png()).unwrap();
}

#[test]
fn multi_format_tar_gz_deb_and_flatpak_with_an_icon() {
    if !cfg!(unix) {
        return;
    }
    let game = sample_game(
        "multi-fmt",
        concat!(
            "linux_formats = [\"tar.gz\", \"deb\", \"flatpak\"]\n",
            "linux_icon = \"assets/icon.png\"\n",
            "linux_app_id = \"org.example.coin_rush\"\n",
            "linux_categories = \"Game;ActionGame;\"\n",
            "linux_maintainer = \"Dev Team <dev@example.org>\"\n",
            "linux_description = \"Fast & fun arcade game\"\n",
            "steam_app_id = 480\n",
        ),
    );
    add_video_and_icon(&game);

    let builder = Linux::with_tools(mock_native_tools(&game.root.join("target/mock-tools")));
    conformance::check(&builder, &game).unwrap();

    let release = game.release(false).unwrap();
    assert!(builder.needs(&game, &release).is_empty());

    let out = game.root.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let artifacts = builder.build(&game, &release, &out).unwrap();
    assert_eq!(artifacts.len(), 3);

    assert_eq!(
        artifacts[0].path,
        PathBuf::from("CoinRush-1.0.0-1-linux-x86_64.tar.gz")
    );
    assert_eq!(artifacts[0].kind, "tar.gz");
    assert_eq!(artifacts[0].signing, Signing::NotNeeded);

    assert_eq!(
        artifacts[1].path,
        PathBuf::from("CoinRush-1.0.0-1-linux-x86_64.deb")
    );
    assert_eq!(artifacts[1].kind, "deb");
    assert_eq!(artifacts[1].signing, Signing::NotNeeded);

    assert_eq!(
        artifacts[2].path,
        PathBuf::from("CoinRush-1.0.0-1-linux-x86_64-flatpak.tar.gz")
    );
    assert_eq!(artifacts[2].kind, "flatpak-bundle");
    assert_eq!(artifacts[2].signing, Signing::NotNeeded);

    // Valve's steam_appid.txt is for a developer's own machine and must not be shipped, whatever is set.
    let tar = read_tar_gz(&out.join(&artifacts[0].path));
    let names: Vec<_> = tar.keys().map(|k| k.split_once('/').unwrap().1).collect();
    assert_eq!(names, ["coin_rush", "version.json", "videos/intro.ogv"]);

    // Check .deb starts with GNU ar magic and exists on disk.
    let deb_bytes = std::fs::read(out.join(&artifacts[1].path)).unwrap();
    assert!(deb_bytes.starts_with(b"!<arch>\n"));

    // Check flatpak bundle contents and determinism.
    let flatpak_path = out.join(&artifacts[2].path);
    let fp = read_tar_gz(&flatpak_path);
    let root = "CoinRush-1.0.0-1-linux-x86_64-flatpak";
    assert_eq!(fp[&format!("{root}/coin_rush")].0, 0o755);
    assert!(!fp.contains_key(&format!("{root}/steam_appid.txt")));
    assert_eq!(fp[&format!("{root}/videos/intro.ogv")].1, b"OGV-INTRO");
    assert_eq!(
        fp[&format!("{root}/org.example.coin_rush.png")].1,
        sample_png()
    );

    let manifest_json: serde_json::Value =
        serde_json::from_slice(&fp[&format!("{root}/org.example.coin_rush.json")].1).unwrap();
    assert_eq!(manifest_json["id"], "org.example.coin_rush");
    assert_eq!(manifest_json["runtime"], "org.freedesktop.Platform");
    assert_eq!(manifest_json["runtime-version"], "24.08");
    let finish = manifest_json["finish-args"].as_array().unwrap();
    for expected in [
        "--socket=wayland",
        "--socket=fallback-x11",
        "--device=dri",
        "--socket=pulseaudio",
        "--device=input",
    ] {
        assert!(
            finish.iter().any(|v| v == expected),
            "missing {expected} in {finish:?}"
        );
    }

    let commands = manifest_json["modules"][0]["build-commands"]
        .as_array()
        .unwrap();
    let video = "install -Dm644 'videos/intro.ogv' '/app/bin/videos/intro.ogv'";
    assert!(commands.iter().any(|c| c == video), "{commands:?}");

    let metainfo =
        std::str::from_utf8(&fp[&format!("{root}/org.example.coin_rush.metainfo.xml")].1).unwrap();
    assert!(
        metainfo.contains("<id>org.example.coin_rush</id>"),
        "{metainfo}"
    );
    assert!(
        metainfo.contains("<release version=\"1.0.0\"/>"),
        "{metainfo}"
    );
    assert!(
        metainfo.contains("Fast &amp; fun arcade game"),
        "description must be XML-escaped: {metainfo}"
    );

    let desktop =
        std::str::from_utf8(&fp[&format!("{root}/org.example.coin_rush.desktop")].1).unwrap();
    assert!(
        desktop.contains("Categories=Game;ActionGame;\n"),
        "{desktop}"
    );

    // Second build produces byte-identical flatpak and deb bundles.
    let out2 = game.root.join("out2");
    std::fs::create_dir_all(&out2).unwrap();
    builder.build(&game, &release, &out2).unwrap();
    assert_eq!(
        std::fs::read(&flatpak_path).unwrap(),
        std::fs::read(out2.join(&artifacts[2].path)).unwrap()
    );
    assert_eq!(
        deb_bytes,
        std::fs::read(out2.join(&artifacts[1].path)).unwrap()
    );

    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn appimage_checks_needs_stages_appdir_and_invokes_appimagetool() {
    if !cfg!(unix) {
        return;
    }
    let game = sample_game(
        "appimage",
        concat!(
            "linux_formats = [\"appimage\"]\n",
            "linux_icon = \"assets/icon.png\"\n",
        ),
    );
    add_video_and_icon(&game);

    let tools_dir = game.root.join("target/mock-tools");
    let tools = mock_native_tools(&tools_dir);

    let missing_tool_builder =
        Linux::with_tools(tools.clone()).with_appimagetool("/nonexistent/appimagetool");
    let release = game.release(false).unwrap();
    let needs = missing_tool_builder.needs(&game, &release);
    assert_eq!(needs.len(), 1, "expected only appimagetool need: {needs:?}");
    assert!(needs[0].what.contains("appimagetool"), "{needs:?}");
    assert!(!needs[0].fix.trim().is_empty());

    let mock_appimagetool = write_script(
        &tools_dir,
        "appimagetool",
        r#"#!/bin/sh
set -eu
here=$(dirname "$0")
appdir="$1"
dest="$2"
printf '%s|%s\n' "${ARCH:-<unset>}" "$appdir" > "$here/appimagetool-call.txt"
test -x "$appdir/AppRun"
test -x "$appdir/usr/bin/coin_rush"
test -f "$appdir/dev.seriousbusiness.coin_rush.desktop"
test -f "$appdir/dev.seriousbusiness.coin_rush.png"
test -f "$appdir/usr/bin/version.json"
test -f "$appdir/usr/bin/videos/intro.ogv"
# As the real one does: the icon the menu entry names must be there.
icon=$(sed -n 's/^Icon=//p' "$appdir"/*.desktop)
test -f "$appdir/$icon.png"
printf 'MOCK-APPIMAGE-PAYLOAD' > "$dest"
"#,
    );

    let builder = Linux::with_tools(tools).with_appimagetool(&mock_appimagetool);
    assert!(builder.needs(&game, &release).is_empty());

    let out = game.root.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let artifacts = builder.build(&game, &release, &out).unwrap();
    assert_eq!(artifacts.len(), 1);
    assert_eq!(
        artifacts[0].path,
        PathBuf::from("CoinRush-1.0.0-1-linux-x86_64.AppImage")
    );
    assert_eq!(artifacts[0].kind, "appimage");
    assert_eq!(artifacts[0].signing, Signing::NotNeeded);
    assert_eq!(
        std::fs::read(out.join(&artifacts[0].path)).unwrap(),
        b"MOCK-APPIMAGE-PAYLOAD"
    );

    let call = std::fs::read_to_string(tools_dir.join("appimagetool-call.txt")).unwrap();
    assert!(call.starts_with("x86_64|"), "{call}");
    assert!(call.contains("target/linterna-appdir/"), "{call}");

    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn invalid_format_icon_and_app_id_metadata_are_rejected() {
    let builder = Linux::with_tools(Tools {
        host_os: "linux",
        host_arch: "x86_64",
        cargo: PathBuf::from("cargo"),
        zig: PathBuf::from("/nonexistent/zig"),
        cargo_zigbuild: PathBuf::from("/nonexistent/cargo-zigbuild"),
        pkg_config: None,
        target_installed: Some(has_target),
    });

    for (label, settings, expected_key) in [
        ("empty-formats", "linux_formats = []\n", "linux_formats"),
        ("bad-format", "linux_formats = [\"rpm\"]\n", "linux_formats"),
        (
            "dup-format",
            "linux_formats = [\"deb\", \"deb\"]\n",
            "linux_formats",
        ),
        (
            "missing-icon",
            "linux_icon = \"missing.png\"\n",
            "linux_icon",
        ),
        (
            "escape-icon",
            "linux_icon = \"../escape.png\"\n",
            "linux_icon",
        ),
        (
            "bad-app-id",
            "linux_app_id = \"notreverse\"\n",
            "linux_app_id",
        ),
        (
            "bad-app-id-char",
            "linux_app_id = \"com.bad/slash\"\n",
            "linux_app_id",
        ),
        (
            "bad-categories",
            "linux_categories = \"Game\"\n",
            "linux_categories",
        ),
        (
            "appimage-without-icon",
            "linux_formats = [\"tar.gz\", \"appimage\"]\n",
            "linux_icon",
        ),
    ] {
        let game = sample_game(label, settings);
        let release = game.release(false).unwrap();
        let needs = builder.needs(&game, &release);
        assert_eq!(needs.len(), 1, "{label}: {needs:?}");
        assert!(needs[0].what.contains(expected_key), "{label}: {needs:?}");
        let err = builder.prepare(&game, &release).unwrap_err();
        assert!(err.to_string().contains(expected_key), "{label}: {err}");
        let _ = std::fs::remove_dir_all(&game.root);
    }

    // Non-PNG file rejected as linux_icon.
    let bad_png_game = sample_game("bad-png", "linux_icon = \"icon.png\"\n");
    std::fs::write(bad_png_game.dir.join("icon.png"), b"not-a-png").unwrap();
    let release = bad_png_game.release(false).unwrap();
    let err = builder.prepare(&bad_png_game, &release).unwrap_err();
    assert!(err.to_string().contains("linux_icon"), "{err}");
    let _ = std::fs::remove_dir_all(&bad_png_game.root);
}
