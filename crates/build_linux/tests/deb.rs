//! Pure-Rust Debian `.deb` packager and Freedesktop `.desktop` metadata tests.

use build_linux::archive::{TarEntry, write_tar_gz};
use build_linux::deb::{
    DebSpec, DesktopEntry, PNG_MAGIC, debian_package_name, encode_deb, render_desktop_entry,
    write_deb,
};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

struct ArMember {
    name: String,
    mtime: String,
    uid: String,
    gid: String,
    mode: String,
    data: Vec<u8>,
}

fn parse_ar(bytes: &[u8]) -> Vec<ArMember> {
    assert!(bytes.len() >= 8, "ar archive too short");
    assert_eq!(&bytes[..8], b"!<arch>\n", "missing GNU ar magic");
    let mut offset = 8;
    let mut members = Vec::new();
    while offset < bytes.len() {
        assert!(
            offset + 60 <= bytes.len(),
            "truncated ar header at {offset}"
        );
        let hdr = &bytes[offset..offset + 60];
        assert_eq!(&hdr[58..60], b"`\n", "missing ar header trailer");
        let field =
            |r: std::ops::Range<usize>| std::str::from_utf8(&hdr[r]).unwrap().trim().to_string();
        let name = field(0..16).trim_end_matches('/').to_string();
        let mtime = field(16..28);
        let uid = field(28..34);
        let gid = field(34..40);
        let mode = field(40..48);
        let size: usize = field(48..58).parse().unwrap();
        offset += 60;
        assert!(offset + size <= bytes.len(), "truncated ar data for {name}");
        let data = bytes[offset..offset + size].to_vec();
        offset += size;
        if size % 2 == 1 {
            assert_eq!(
                bytes[offset], b'\n',
                "odd ar member must have '\\n' padding"
            );
            offset += 1;
        }
        members.push(ArMember {
            name,
            mtime,
            uid,
            gid,
            mode,
            data,
        });
    }
    assert_eq!(offset, bytes.len());
    members
}

/// Every entry in order: its path, kind, mode, owner and group, and bytes.
type Listed = (String, u8, u32, (u64, u64), Vec<u8>);

/// The files of an archive, with their modes.
fn parse_tar_gz(gz: &[u8]) -> BTreeMap<String, (u32, Vec<u8>)> {
    let files = list_tar_gz(gz).into_iter().filter(|e| e.1 == b'0');
    files.map(|e| (e.0, (e.2, e.4))).collect()
}

fn list_tar_gz(gz: &[u8]) -> Vec<Listed> {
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
        let owner = (oct(&header[108..116]), oct(&header[116..124]));
        entries.push((full, header[156], mode, owner, bytes));
    }
    entries
}

fn temp_deb(label: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "build-linux-deb-{label}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    dir.join("game.deb")
}

fn sample_png() -> Vec<u8> {
    let mut bytes = PNG_MAGIC.to_vec();
    bytes.extend_from_slice(b"\0\0\0\rIHDR-mock-png-data");
    bytes
}

fn sample_spec<'a>(videos: &'a [(String, Vec<u8>)], icon: Option<&'a [u8]>) -> DebSpec<'a> {
    DebSpec {
        package: "coin_rush",
        display_name: "Coin Rush",
        version: "1.2.3",
        build: 7,
        target: "x86_64-unknown-linux-gnu",
        glibc: "2.28",
        app_id: "dev.seriousbusiness.coin_rush",
        categories: "Game;ArcadeGame;",
        maintainer: "Linterna Studio <dev@example.com>",
        description: "Collect coins fast",
        binary: b"\x7fELF-MOCK-GAME-BINARY",
        version_json: b"{\"version\":\"1.2.3\",\"build\":7}\n",
        videos,
        icon_png: icon,
    }
}

#[test]
fn deb_contains_valid_ar_members_control_and_data_layout() {
    let videos = vec![("intro.ogv".to_string(), b"OggS-intro-video".to_vec())];
    let icon = sample_png();
    let spec = sample_spec(&videos, Some(&icon));
    let deb_bytes = encode_deb(&spec).unwrap();

    let members = parse_ar(&deb_bytes);
    let names: Vec<&str> = members.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(
        names,
        vec!["debian-binary", "control.tar.gz", "data.tar.gz"]
    );
    for member in &members {
        assert_eq!(member.mtime, "0");
        assert_eq!(member.uid, "0");
        assert_eq!(member.gid, "0");
        assert_eq!(member.mode, "100644");
    }
    assert_eq!(members[0].data, b"2.0\n");

    let control_entries = parse_tar_gz(&members[1].data);
    assert_eq!(control_entries.len(), 1);
    let (ctrl_mode, ctrl_bytes) = control_entries.get("./control").expect("missing ./control");
    assert_eq!(*ctrl_mode, 0o644);
    let ctrl = std::str::from_utf8(ctrl_bytes).unwrap();
    assert!(ctrl.contains("Package: coin-rush\n"), "{ctrl}");
    assert!(ctrl.contains("Version: 1.2.3-7\n"), "{ctrl}");
    assert!(ctrl.contains("Architecture: amd64\n"), "{ctrl}");
    assert!(
        ctrl.contains("Maintainer: Linterna Studio <dev@example.com>\n"),
        "{ctrl}"
    );
    assert!(ctrl.contains("Section: games\n"), "{ctrl}");
    assert!(ctrl.contains("Priority: optional\n"), "{ctrl}");
    assert!(ctrl.contains("Installed-Size: 1\n"), "{ctrl}");
    assert!(
        ctrl.contains("Depends: libc6 (>= 2.28), libasound2 | libasound2t64, libudev1\n"),
        "{ctrl}"
    );
    assert!(
        ctrl.ends_with("Description: Coin Rush\n Collect coins fast\n"),
        "{ctrl}"
    );

    let data = parse_tar_gz(&members[2].data);
    let (bin_mode, bin_bytes) = data.get("./usr/lib/coin-rush/coin-rush").unwrap();
    assert_eq!(*bin_mode, 0o755);
    assert_eq!(bin_bytes, b"\x7fELF-MOCK-GAME-BINARY");

    let (ver_mode, ver_bytes) = data.get("./usr/lib/coin-rush/version.json").unwrap();
    assert_eq!(*ver_mode, 0o644);
    assert_eq!(ver_bytes, b"{\"version\":\"1.2.3\",\"build\":7}\n");

    let (vid_mode, vid_bytes) = data.get("./usr/lib/coin-rush/videos/intro.ogv").unwrap();
    assert_eq!(*vid_mode, 0o644);
    assert_eq!(vid_bytes, b"OggS-intro-video");

    let (launch_mode, launch_bytes) = data.get("./usr/bin/coin-rush").unwrap();
    assert_eq!(*launch_mode, 0o755);
    assert_eq!(
        std::str::from_utf8(launch_bytes).unwrap(),
        "#!/bin/sh\nexec /usr/lib/coin-rush/coin-rush \"$@\"\n"
    );

    let (desk_mode, desk_bytes) = data
        .get("./usr/share/applications/dev.seriousbusiness.coin_rush.desktop")
        .unwrap();
    assert_eq!(*desk_mode, 0o644);
    let desk = std::str::from_utf8(desk_bytes).unwrap();
    assert!(desk.starts_with("[Desktop Entry]\n"), "{desk}");
    assert!(desk.contains("Type=Application\n"), "{desk}");
    assert!(desk.contains("Name=Coin Rush\n"), "{desk}");
    assert!(desk.contains("Exec=/usr/bin/coin-rush\n"), "{desk}");
    assert!(
        desk.contains("Icon=dev.seriousbusiness.coin_rush\n"),
        "{desk}"
    );
    assert!(desk.contains("Categories=Game;ArcadeGame;\n"), "{desk}");
    assert!(desk.contains("Terminal=false\n"), "{desk}");

    let (icon_mode, icon_bytes) = data
        .get("./usr/share/icons/hicolor/256x256/apps/dev.seriousbusiness.coin_rush.png")
        .unwrap();
    assert_eq!(*icon_mode, 0o644);
    assert_eq!(icon_bytes, &icon);
}

/// `dpkg` unpacks an entry only into a folder that exists or that the archive listed before.
#[test]
fn every_folder_is_listed_before_what_is_in_it() {
    let deep = format!("{}/clip.ogv", ["a-long-folder-name"; 9].join("/"));
    let videos = vec![
        ("intro.ogv".to_string(), b"one".to_vec()),
        ("act-2/end.ogv".to_string(), b"two".to_vec()),
        (deep.clone(), b"three".to_vec()),
    ];
    let icon = sample_png();
    let members = parse_ar(&encode_deb(&sample_spec(&videos, Some(&icon))).unwrap());
    let entries = list_tar_gz(&members[2].data);
    assert_eq!(entries[0].0, "./");
    let mut folders = Vec::new();
    for (path, kind, mode, owner, bytes) in &entries {
        assert_eq!(*owner, (0, 0), "{path}");
        let path = path.trim_end_matches('/');
        if let Some((parent, _)) = path.rsplit_once('/') {
            assert!(
                folders.iter().any(|f| f == parent),
                "{parent} is not listed before {path}"
            );
        }
        if *kind == b'5' {
            assert_eq!((*mode, bytes.len()), (0o755, 0), "{path}");
            assert!(!folders.iter().any(|f| f == path), "{path} is listed twice");
            folders.push(path.to_string());
        } else {
            assert_eq!(*kind, b'0', "{path}");
        }
    }
    for folder in [
        "./usr",
        "./usr/bin",
        "./usr/lib/coin-rush/videos/act-2",
        "./usr/share/applications",
    ] {
        assert!(folders.iter().any(|f| f == folder), "{folder}: {folders:?}");
    }
    let files = parse_tar_gz(&members[2].data);
    assert_eq!(
        files[&format!("./usr/lib/coin-rush/videos/{deep}")].1,
        b"three"
    );
    let control = list_tar_gz(&members[1].data);
    assert_eq!(control.last().unwrap().0, "./control");
}

#[test]
fn a_portable_archive_still_lists_only_files() {
    let path = temp_deb("portable");
    let entry = TarEntry {
        path: "game/videos/a.ogv".into(),
        bytes: b"a".to_vec(),
        mode: 0o644,
    };
    write_tar_gz(&path, &[entry]).unwrap();
    let entries = list_tar_gz(&std::fs::read(&path).unwrap());
    assert_eq!(entries.len(), 1);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn deb_supports_arm64_omits_optional_files_and_is_deterministic() {
    let videos = Vec::new();
    let mut spec = sample_spec(&videos, None);
    spec.target = "aarch64-unknown-linux-gnu";

    let path_a = temp_deb("det-a");
    let path_b = temp_deb("det-b");
    write_deb(&path_a, &spec).unwrap();
    write_deb(&path_b, &spec).unwrap();
    let bytes_a = std::fs::read(&path_a).unwrap();
    let bytes_b = std::fs::read(&path_b).unwrap();
    assert_eq!(bytes_a, bytes_b, ".deb output must be deterministic");

    let members = parse_ar(&bytes_a);
    let control = parse_tar_gz(&members[1].data);
    let ctrl = std::str::from_utf8(&control["./control"].1).unwrap();
    assert!(ctrl.contains("Architecture: arm64\n"), "{ctrl}");

    let data = parse_tar_gz(&members[2].data);
    assert!(
        !data
            .keys()
            .any(|k| k.starts_with("./usr/share/icons/") || k.contains("/videos/"))
    );

    let _ = std::fs::remove_dir_all(path_a.parent().unwrap());
    let _ = std::fs::remove_dir_all(path_b.parent().unwrap());
}

#[test]
fn helpers_and_deb_reject_invalid_metadata() {
    assert_eq!(debian_package_name("Coin_Rush_2").unwrap(), "coin-rush-2");
    for bad_pkg in ["", "a", "-bad", "_bad", "bad/pkg", "bad pkg", "bad\npkg"] {
        assert!(
            debian_package_name(bad_pkg).is_err(),
            "expected error for package {bad_pkg:?}"
        );
    }

    let rendered = render_desktop_entry(&DesktopEntry {
        name: "Coin Rush",
        exec: "/usr/bin/coin-rush",
        icon: "dev.seriousbusiness.coin_rush",
        categories: "Game;",
        comment: None,
    })
    .unwrap();
    assert!(rendered.contains("Type=Application\n"));
    assert!(!rendered.contains("Comment="));

    assert!(
        render_desktop_entry(&DesktopEntry {
            name: "Bad\nName",
            exec: "/usr/bin/coin-rush",
            icon: "dev.seriousbusiness.coin_rush",
            categories: "Game;",
            comment: None,
        })
        .is_err()
    );
    assert!(
        render_desktop_entry(&DesktopEntry {
            name: "Coin Rush",
            exec: "/usr/bin/coin-rush",
            icon: "dev.seriousbusiness.coin_rush",
            categories: "Game",
            comment: None,
        })
        .is_err()
    );

    let videos = Vec::new();
    let bad_arch = DebSpec {
        target: "riscv64gc-unknown-linux-gnu",
        ..sample_spec(&videos, None)
    };
    assert!(encode_deb(&bad_arch).is_err());

    let empty_bin = DebSpec {
        binary: b"",
        ..sample_spec(&videos, None)
    };
    assert!(encode_deb(&empty_bin).is_err());

    let bad_icon = DebSpec {
        icon_png: Some(b"NOT-A-PNG"),
        ..sample_spec(&videos, None)
    };
    assert!(encode_deb(&bad_icon).is_err());

    let bad_app_id = DebSpec {
        app_id: "single_segment",
        ..sample_spec(&videos, None)
    };
    assert!(encode_deb(&bad_app_id).is_err());

    let bad_version = DebSpec {
        version: "v1.0.0",
        ..sample_spec(&videos, None)
    };
    assert!(encode_deb(&bad_version).is_err());
}
