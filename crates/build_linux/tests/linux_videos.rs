//! Linux release archives stage clips from `assets.json` in `videos/` beside the executable.

use build_linux::{Linux, Tools};
use builders::{Builder, conformance};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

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

fn read_tar_gz_entries(path: &Path) -> Vec<(String, u32, Vec<u8>)> {
    let gz = std::fs::read(path).unwrap();
    let tar = miniz_oxide::inflate::decompress_to_vec(&gz[10..gz.len() - 8]).unwrap();
    let mut entries = Vec::new();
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
        entries.push((full, mode, bytes));
    }
    entries
}

#[test]
fn clips_from_assets_json_are_packaged_beside_the_linux_binary() {
    if !cfg!(unix) {
        return;
    }
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "build-linux-videos-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let game = conformance::sample_game(&dir).unwrap();

    std::fs::create_dir_all(game.dir.join("videos/chapter")).unwrap();
    std::fs::write(game.dir.join("videos/intro.ogv"), b"INTRO-CLIP-BYTES").unwrap();
    std::fs::write(game.dir.join("videos/chapter/outro.ogv"), b"OUTRO-CLIP").unwrap();
    let manifest = r#"{
        "images": {},
        "videos": {
            "intro": {"path": "intro.ogv", "license": "CC0-1.0", "attribution": "a"},
            "outro": {"path": "chapter/outro.ogv", "license": "CC0-1.0", "attribution": "b"}
        }
    }"#;
    std::fs::write(game.dir.join("assets.json"), manifest).unwrap();

    let tools_dir = game.root.join("target/mock-tools");
    let mock_zig = write_script(
        &tools_dir,
        "zig",
        r#"#!/bin/sh
set -eu
out=""
while [ $# -gt 0 ]; do
    if [ "$1" = "-o" ]; then out="$2"; shift 2; continue; fi
    shift
done
printf 'STUB' > "$out"
"#,
    );
    let mock_zigbuild = write_script(&tools_dir, "cargo-zigbuild", "#!/bin/sh\nexit 0\n");
    let mock_pc = write_script(&tools_dir, "pkg-config", "#!/bin/sh\nexit 0\n");
    let mock_cargo = write_script(
        &tools_dir,
        "cargo",
        r#"#!/bin/sh
set -eu
bin="$PWD/target/x86_64-unknown-linux-gnu/release/coin_rush"
mkdir -p "$(dirname "$bin")"
printf '\177ELF' > "$bin"
printf '{"reason":"compiler-artifact","target":{"name":"coin_rush","kind":["bin"]},"executable":"%s"}\n' "$bin"
"#,
    );

    let builder = Linux::with_tools(Tools {
        host_os: "macos",
        host_arch: "aarch64",
        cargo: mock_cargo,
        zig: mock_zig,
        cargo_zigbuild: mock_zigbuild,
        pkg_config: Some(mock_pc),
        target_installed: Some(has_target),
    });

    let out = game.root.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let artifacts = builder
        .build(&game, &game.release(false).unwrap(), &out)
        .unwrap();
    assert_eq!(artifacts.len(), 1);

    let entries = read_tar_gz_entries(&out.join(&artifacts[0].path));
    let intro = entries
        .iter()
        .find(|(p, _, _)| p == "CoinRush-1.0.0-1-linux-x86_64/videos/intro.ogv")
        .expect("missing intro.ogv in tar.gz");
    assert_eq!(intro.1, 0o644);
    assert_eq!(intro.2, b"INTRO-CLIP-BYTES");

    let outro = entries
        .iter()
        .find(|(p, _, _)| p == "CoinRush-1.0.0-1-linux-x86_64/videos/chapter/outro.ogv")
        .expect("missing chapter/outro.ogv in tar.gz");
    assert_eq!(outro.1, 0o644);
    assert_eq!(outro.2, b"OUTRO-CLIP");

    let _ = std::fs::remove_dir_all(&dir);
}
