//! Windows release builds carry the game's `videos/` clips beside `<package>.exe` inside the `.zip`.

use build_windows::{Tools, Windows};
use builders::{Builder, conformance};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

const MOCK_CARGO: &str = r#"#!/bin/sh
set -eu
target=""
prev=""
for arg in "$@"; do
    if [ "$prev" = "--target" ]; then
        target="$arg"
    fi
    prev="$arg"
done
exe="$PWD/target/$target/release/coin_rush.exe"
mkdir -p "$(dirname "$exe")"
printf 'MZ-EXE' > "$exe"
printf '{"reason":"compiler-artifact","target":{"name":"coin_rush","kind":["bin"]},"executable":"%s"}\n' "$exe"
"#;

fn read_u16(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
}

fn read_u32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn read_zip_entries(path: &Path) -> BTreeMap<String, Vec<u8>> {
    let bytes = std::fs::read(path).unwrap();
    let eocd = bytes.len() - 22;
    let count = read_u16(&bytes, eocd + 10) as usize;
    let mut cd_pos = read_u32(&bytes, eocd + 16) as usize;
    let mut out = BTreeMap::new();
    for _ in 0..count {
        let method = read_u16(&bytes, cd_pos + 10);
        let comp_size = read_u32(&bytes, cd_pos + 20) as usize;
        let name_len = read_u16(&bytes, cd_pos + 28) as usize;
        let extra_len = read_u16(&bytes, cd_pos + 30) as usize;
        let comment_len = read_u16(&bytes, cd_pos + 32) as usize;
        let local_offset = read_u32(&bytes, cd_pos + 42) as usize;
        let name = std::str::from_utf8(&bytes[cd_pos + 46..cd_pos + 46 + name_len])
            .unwrap()
            .to_string();
        cd_pos += 46 + name_len + extra_len + comment_len;

        let local_name_len = read_u16(&bytes, local_offset + 26) as usize;
        let local_extra_len = read_u16(&bytes, local_offset + 28) as usize;
        let start = local_offset + 30 + local_name_len + local_extra_len;
        let payload = &bytes[start..start + comp_size];
        let data = match method {
            0 => payload.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec(payload).unwrap(),
            other => panic!("unexpected zip method {other}"),
        };
        out.insert(name, data);
    }
    out
}

#[test]
fn clips_from_assets_json_are_packaged_beside_the_windows_exe() {
    if !cfg!(unix) {
        return;
    }
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("build-win-videos-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let game = conformance::sample_game(&dir).unwrap();

    std::fs::create_dir_all(game.dir.join("videos/cutscenes")).unwrap();
    let clip_bytes = b"OggS-windows-intro-clip-payload".repeat(8);
    std::fs::write(game.dir.join("videos/intro.ogv"), &clip_bytes).unwrap();
    std::fs::write(game.dir.join("videos/cutscenes/end.ogv"), b"end-clip").unwrap();
    let manifest = r#"{
        "images": {},
        "videos": {
            "intro": {"path": "intro.ogv", "license": "CC0-1.0", "attribution": "x"},
            "outro": {"path": "cutscenes/end.ogv", "license": "CC0-1.0", "attribution": "x"}
        }
    }"#;
    std::fs::write(game.dir.join("assets.json"), manifest).unwrap();

    let mock_cargo = game.root.join("target/mock-tools/cargo");
    std::fs::create_dir_all(mock_cargo.parent().unwrap()).unwrap();
    std::fs::write(&mock_cargo, MOCK_CARGO).unwrap();
    let chmod = Command::new("chmod")
        .arg("+x")
        .arg(&mock_cargo)
        .status()
        .unwrap();
    assert!(chmod.success());

    let builder = Windows::with_tools(Tools {
        host_os: "windows",
        cargo: mock_cargo,
        cargo_xwin: "cargo-xwin".into(),
        llvm_bin: None,
        target_installed: Some(|_, _| true),
    });

    let out = game.root.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let release = game.release(false).unwrap();
    let artifacts = builder.build(&game, &release, &out).unwrap();
    assert_eq!(artifacts.len(), 1);

    let entries = read_zip_entries(&out.join(&artifacts[0].path));
    assert_eq!(
        entries
            .get("CoinRush-1.0.0-1-windows-x86_64/videos/intro.ogv")
            .unwrap(),
        &clip_bytes
    );
    assert_eq!(
        entries
            .get("CoinRush-1.0.0-1-windows-x86_64/videos/cutscenes/end.ogv")
            .unwrap(),
        b"end-clip"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
