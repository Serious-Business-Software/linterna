//! Tests for the pure-Rust Windows `.res` compiler (`RT_VERSION`, `RT_ICON`, `RT_GROUP_ICON`)
//! and its wiring into `build_windows`.

use build_windows::resources::{ResourceSpec, compile_res};
use build_windows::{Tools, Windows};
use builders::{Builder, GameInfo, conformance};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

const MOCK_CARGO: &str = r#"#!/bin/sh
set -eu
here=$(dirname "$0")
printf '%s\n' "${CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS:-}" > "$here/rustflags_x64.txt"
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
printf 'MZ-FAKE-PE' > "$exe"
printf '{"reason":"compiler-artifact","target":{"name":"coin_rush","kind":["bin"]},"executable":"%s"}\n' "$exe"
"#;

fn unique_dir(label: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "build-win-res-{}-{}-{n}",
        std::process::id(),
        label
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}

fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

struct ResEntry<'a> {
    type_id: u16,
    name_id: u16,
    lang_id: u16,
    data: &'a [u8],
}

fn parse_res(bytes: &[u8]) -> Vec<ResEntry<'_>> {
    assert!(bytes.len() >= 32, "res shorter than 32-byte header");
    // Verify 32-byte empty header magic.
    assert_eq!(u32_at(bytes, 0), 0);
    assert_eq!(u32_at(bytes, 4), 32);
    assert_eq!(u16_at(bytes, 8), 0xFFFF);
    assert_eq!(u16_at(bytes, 10), 0);
    assert_eq!(u16_at(bytes, 12), 0xFFFF);
    assert_eq!(u16_at(bytes, 14), 0);

    let mut pos = 32;
    let mut entries = Vec::new();
    while pos < bytes.len() {
        assert_eq!(pos % 4, 0, "RESOURCEHEADER must be 4-byte aligned");
        let data_size = u32_at(bytes, pos) as usize;
        let header_size = u32_at(bytes, pos + 4) as usize;
        assert_eq!(header_size, 32);
        assert_eq!(u16_at(bytes, pos + 8), 0xFFFF);
        let type_id = u16_at(bytes, pos + 10);
        assert_eq!(u16_at(bytes, pos + 12), 0xFFFF);
        let name_id = u16_at(bytes, pos + 14);
        let lang_id = u16_at(bytes, pos + 22);
        let data_start = pos + header_size;
        let data = &bytes[data_start..data_start + data_size];
        entries.push(ResEntry {
            type_id,
            name_id,
            lang_id,
            data,
        });
        pos = (data_start + data_size + 3) & !3;
    }
    entries
}

fn decode_utf16_nul(bytes: &[u8]) -> (String, usize) {
    let mut units = Vec::new();
    let mut i = 0;
    while i + 1 < bytes.len() {
        let u = u16_at(bytes, i);
        i += 2;
        if u == 0 {
            break;
        }
        units.push(u);
    }
    (String::from_utf16(&units).unwrap(), i)
}

fn parse_version_strings(ver_data: &[u8]) -> (Vec<u32>, BTreeMap<String, String>, (u16, u16)) {
    let total_len = u16_at(ver_data, 0) as usize;
    assert_eq!(total_len, ver_data.len());
    assert_eq!(u16_at(ver_data, 2), 52); // VS_FIXEDFILEINFO size
    assert_eq!(u16_at(ver_data, 4), 0); // binary
    let (root_key, key_bytes) = decode_utf16_nul(&ver_data[6..]);
    assert_eq!(root_key, "VS_VERSION_INFO");
    let ffi_off = (6 + key_bytes + 3) & !3;
    let fixed: Vec<u32> = (0..13).map(|i| u32_at(ver_data, ffi_off + i * 4)).collect();

    let mut strings = BTreeMap::new();
    let mut translation = (0u16, 0u16);
    let mut pos = (ffi_off + 52 + 3) & !3;
    while pos < ver_data.len() {
        let blen = u16_at(ver_data, pos) as usize;
        let block = &ver_data[pos..pos + blen];
        let (bkey, kb) = decode_utf16_nul(&block[6..]);
        let mut cpos = (6 + kb + 3) & !3;
        if bkey == "StringFileInfo" {
            let tlen = u16_at(block, cpos) as usize;
            let table = &block[cpos..cpos + tlen];
            let (tkey, tkb) = decode_utf16_nul(&table[6..]);
            assert_eq!(tkey, "040904B0");
            let mut spos = (6 + tkb + 3) & !3;
            while spos < table.len() {
                let slen = u16_at(table, spos) as usize;
                let sval_words = u16_at(table, spos + 2) as usize;
                assert_eq!(u16_at(table, spos + 4), 1);
                let sb = &table[spos..spos + slen];
                let (sk, skb) = decode_utf16_nul(&sb[6..]);
                let voff = (6 + skb + 3) & !3;
                let (sv, svb) = decode_utf16_nul(&sb[voff..]);
                assert_eq!(svb / 2, sval_words);
                strings.insert(sk, sv);
                spos = (spos + slen + 3) & !3;
            }
        } else if bkey == "VarFileInfo" {
            while cpos < block.len() {
                let vlen = u16_at(block, cpos) as usize;
                let vb = &block[cpos..cpos + vlen];
                let (vk, vkb) = decode_utf16_nul(&vb[6..]);
                assert_eq!(vk, "Translation");
                assert_eq!(u16_at(vb, 2), 4);
                assert_eq!(u16_at(vb, 4), 0);
                let voff = (6 + vkb + 3) & !3;
                translation = (u16_at(vb, voff), u16_at(vb, voff + 2));
                cpos = (cpos + vlen + 3) & !3;
            }
        }
        pos = (pos + blen + 3) & !3;
    }
    (fixed, strings, translation)
}

fn make_png(width: u32, height: u32) -> Vec<u8> {
    let mut buf = Vec::new();
    let mut enc = png::Encoder::new(&mut buf, width, height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().unwrap();
    let pixels = vec![0xFFu8; (width * height * 4) as usize];
    writer.write_image_data(&pixels).unwrap();
    drop(writer);
    buf
}

fn make_ico(entries: &[(u8, u8, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    let mut offset = (6 + entries.len() * 16) as u32;
    for (w, h, data) in entries {
        out.extend_from_slice(&[*w, *h, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += data.len() as u32;
    }
    for (_, _, data) in entries {
        out.extend_from_slice(data);
    }
    out
}

#[test]
fn compiles_rt_version_with_fixed_info_strings_and_translation() {
    let spec = ResourceSpec {
        package: "coin_rush",
        product_name: "Coin Rush",
        description: "Fast arcade coin collector",
        company: "Serious Business Software",
        version: "2.4.7",
        build: 39,
        icon_path: None,
    };
    let bytes = compile_res(&spec).unwrap();
    let res = parse_res(&bytes);
    assert_eq!(res.len(), 1);
    assert_eq!(res[0].type_id, 16);
    assert_eq!(res[0].name_id, 1);
    assert_eq!(res[0].lang_id, 0x0409);

    let (fixed, strings, trans) = parse_version_strings(res[0].data);
    assert_eq!(fixed[0], 0xFEEF_04BD);
    assert_eq!(fixed[1], 0x0001_0000);
    assert_eq!(fixed[2], (2 << 16) | 4);
    assert_eq!(fixed[3], (7 << 16) | 39);
    assert_eq!(fixed[4], (2 << 16) | 4);
    assert_eq!(fixed[5], (7 << 16) | 39);
    assert_eq!(fixed[8], 0x0004_0004);
    assert_eq!(fixed[9], 0x1);

    assert_eq!(strings.get("ProductName").unwrap(), "Coin Rush");
    assert_eq!(
        strings.get("FileDescription").unwrap(),
        "Fast arcade coin collector"
    );
    assert_eq!(
        strings.get("CompanyName").unwrap(),
        "Serious Business Software"
    );
    assert_eq!(strings.get("FileVersion").unwrap(), "2.4.7.39");
    assert_eq!(strings.get("ProductVersion").unwrap(), "2.4.7");
    assert_eq!(strings.get("OriginalFilename").unwrap(), "coin_rush.exe");
    assert_eq!(strings.get("InternalName").unwrap(), "coin_rush");
    assert_eq!(trans, (0x0409, 0x04B0));
}

#[test]
fn embeds_ico_and_png_icons_as_rt_icon_and_rt_group_icon() {
    let dir = unique_dir("icons");

    // 1) Multi-entry .ico (one DIB entry + one 256x256 PNG entry)
    let mut dib = vec![0u8; 40 + 64];
    dib[0..4].copy_from_slice(&40u32.to_le_bytes());
    let png256 = make_png(256, 256);
    let ico_path = dir.join("app.ico");
    std::fs::write(
        &ico_path,
        make_ico(&[(16, 16, dib.clone()), (0, 0, png256.clone())]),
    )
    .unwrap();

    let ico_res = compile_res(&ResourceSpec {
        package: "coin_rush",
        product_name: "Coin Rush",
        description: "Coin Rush",
        company: "",
        version: "1.0.0",
        build: 1,
        icon_path: Some(&ico_path),
    })
    .unwrap();
    let entries = parse_res(&ico_res);
    assert_eq!(entries.len(), 4); // 2 RT_ICON + 1 RT_GROUP_ICON + 1 RT_VERSION
    assert_eq!((entries[0].type_id, entries[0].name_id), (3, 1));
    assert_eq!(entries[0].data, dib.as_slice());
    assert_eq!((entries[1].type_id, entries[1].name_id), (3, 2));
    assert_eq!(entries[1].data, png256.as_slice());
    assert_eq!((entries[2].type_id, entries[2].name_id), (14, 1));
    assert_eq!(u16_at(entries[2].data, 4), 2);
    assert_eq!(entries[2].data[6], 16);
    assert_eq!(u16_at(entries[2].data, 18), 1); // nId 1
    assert_eq!(entries[2].data[20], 0); // 256 -> 0
    assert_eq!(u16_at(entries[2].data, 32), 2); // nId 2

    // 2) Direct 256x256 .png icon (encoded as width=0, height=0)
    let png_path = dir.join("app.png");
    std::fs::write(&png_path, &png256).unwrap();
    let png_res = compile_res(&ResourceSpec {
        package: "coin_rush",
        product_name: "Coin Rush",
        description: "Coin Rush",
        company: "",
        version: "1.0.0",
        build: 1,
        icon_path: Some(&png_path),
    })
    .unwrap();
    let png_entries = parse_res(&png_res);
    assert_eq!(png_entries.len(), 3);
    assert_eq!((png_entries[0].type_id, png_entries[0].name_id), (3, 1));
    assert_eq!(png_entries[0].data, png256.as_slice());
    assert_eq!((png_entries[1].type_id, png_entries[1].name_id), (14, 1));
    assert_eq!(png_entries[1].data[6], 0); // 256 -> 0
    assert_eq!(png_entries[1].data[7], 0); // 256 -> 0
    assert_eq!(u32_at(png_entries[1].data, 14) as usize, png256.len());
    assert_eq!(u16_at(png_entries[1].data, 18), 1);

    // 3) Smaller 32x32 .png icon preserves exact width/height
    let png32_path = dir.join("small.png");
    std::fs::write(&png32_path, make_png(32, 32)).unwrap();
    let small_res = compile_res(&ResourceSpec {
        package: "coin_rush",
        product_name: "Coin Rush",
        description: "Coin Rush",
        company: "",
        version: "1.0.0",
        build: 1,
        icon_path: Some(&png32_path),
    })
    .unwrap();
    let small_entries = parse_res(&small_res);
    assert_eq!(small_entries[1].data[6], 32);
    assert_eq!(small_entries[1].data[7], 32);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rejects_missing_invalid_and_corrupt_icons() {
    let dir = unique_dir("bad-icons");
    let cases = [
        ("missing.ico", None),
        ("bad.bmp", Some(b"BM0000".to_vec())),
        ("trunc.ico", Some(vec![0, 0, 1])),
        ("zero_count.ico", Some(vec![0, 0, 1, 0, 0, 0])),
        ("corrupt.png", Some(b"not-a-png-file".to_vec())),
        ("too_big.png", Some(make_png(512, 512))),
    ];
    for (name, content) in cases {
        let path = dir.join(name);
        if let Some(bytes) = content {
            std::fs::write(&path, bytes).unwrap();
        }
        let err = compile_res(&ResourceSpec {
            package: "coin_rush",
            product_name: "Coin Rush",
            description: "Coin Rush",
            company: "",
            version: "1.0.0",
            build: 1,
            icon_path: Some(&path),
        })
        .unwrap_err();
        assert!(!err.to_string().is_empty(), "{name} should fail cleanly");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn build_compiles_res_file_and_passes_link_arg_in_target_rustflags() {
    if !cfg!(unix) {
        return;
    }
    let dir = unique_dir("build-wiring");
    let game = conformance::sample_game(&dir).unwrap();
    let icon_rel = "assets/icon.png";
    let icon_abs = game.dir.join(icon_rel);
    std::fs::create_dir_all(icon_abs.parent().unwrap()).unwrap();
    std::fs::write(&icon_abs, make_png(64, 64)).unwrap();

    let manifest = game.dir.join("Cargo.toml");
    let mut text = std::fs::read_to_string(&manifest).unwrap();
    text += "\n[package.metadata.linterna]\n";
    text += "windows_icon = \"assets/icon.png\"\n";
    text += "windows_company = \"Linterna Studio\"\n";
    text += "windows_description = \"Arcade Platformer\"\n";
    std::fs::write(&manifest, text).unwrap();
    let game = GameInfo::load(&dir, "coin_rush").unwrap();

    let tools_dir = game.root.join("target/mock-tools");
    let mock_cargo = tools_dir.join("cargo");
    std::fs::create_dir_all(&tools_dir).unwrap();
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
    let release = game.release(false).unwrap();
    let out = game.root.join("out");
    std::fs::create_dir_all(&out).unwrap();
    builder.build(&game, &release, &out).unwrap();

    let expected_res = game
        .root
        .join("target/linterna-windows-res/coin_rush-x86_64-pc-windows-msvc.res");
    assert!(
        expected_res.is_file(),
        "expected compiled .res at {}",
        expected_res.display()
    );

    let flags = std::fs::read_to_string(tools_dir.join("rustflags_x64.txt")).unwrap();
    let expected_arg = format!("-C link-arg={}", expected_res.display());
    assert!(
        flags.contains(&expected_arg),
        "missing .res link-arg in {flags}"
    );
    assert!(flags.contains("-C target-feature=+crt-static"), "{flags}");
    assert!(flags.contains("-C link-arg=/SUBSYSTEM:WINDOWS"), "{flags}");

    let res_bytes = std::fs::read(&expected_res).unwrap();
    let entries = parse_res(&res_bytes);
    assert_eq!(entries.len(), 3); // RT_ICON + RT_GROUP_ICON + RT_VERSION
    let (_, strings, _) = parse_version_strings(entries[2].data);
    assert_eq!(strings.get("CompanyName").unwrap(), "Linterna Studio");
    assert_eq!(strings.get("FileDescription").unwrap(), "Arcade Platformer");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rejects_invalid_windows_resource_metadata() {
    let dir = unique_dir("bad-meta");
    let game = conformance::sample_game(&dir).unwrap();
    let manifest = game.dir.join("Cargo.toml");
    let base = std::fs::read_to_string(&manifest).unwrap();
    let builder = Windows::with_tools(Tools {
        host_os: "windows",
        cargo: "cargo".into(),
        cargo_xwin: "cargo-xwin".into(),
        llvm_bin: None,
        target_installed: Some(|_, _| true),
    });
    for (setting, key) in [
        ("windows_icon = \"../escape.ico\"\n", "windows_icon"),
        ("windows_icon = \"missing.ico\"\n", "windows_icon"),
        ("windows_company = 123\n", "windows_company"),
        ("windows_description = false\n", "windows_description"),
    ] {
        std::fs::write(
            &manifest,
            format!("{base}\n[package.metadata.linterna]\n{setting}"),
        )
        .unwrap();
        let loaded = GameInfo::load(&dir, "coin_rush").unwrap();
        let release = loaded.release(false).unwrap();
        assert!(
            builder
                .needs(&loaded, &release)
                .iter()
                .any(|n| n.what.contains(key)),
            "expected need for {key}"
        );
        assert!(
            builder
                .prepare(&loaded, &release)
                .unwrap_err()
                .to_string()
                .contains(key),
            "expected prepare error for {key}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
