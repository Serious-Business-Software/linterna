//! Tests for web packaging polish: RFC 1952 `.gz` sidecars, root-`index.html` PKZIP archives,
//! portal hooks (`itch`, `discord`, `poki`, `crazygames`), and manifest setting validation.

use build_web::Web;
use build_web::package::{apply_portal, crc32, package_site, precompress_site, write_site_zip};
use builders::{Builder, GameInfo, Release, Signing, conformance};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

fn temp_dir(label: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "build-web-polish-{label}-{}-{n}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn game_with_metadata(label: &str, extra_linterna_toml: &str) -> GameInfo {
    let dir = temp_dir(label);
    let game = conformance::sample_game(&dir).unwrap();
    fs::write(game.dir.join("coin_rush.json"), "{}").unwrap();
    let manifest = game.dir.join("Cargo.toml");
    let mut text = fs::read_to_string(&manifest).unwrap();
    text += "\n[features]\nwindow = []\n\n[package.metadata.linterna]\n";
    text += extra_linterna_toml;
    text += "\n[dependencies]\nlinterna = { path = \"../linterna\" }\n";
    fs::write(&manifest, text).unwrap();
    GameInfo::load(&dir, "coin_rush").unwrap()
}

fn sample_release() -> Release {
    Release {
        version: "1.2.3".into(),
        build: 7,
        signed: false,
    }
}

struct ParsedZipEntry {
    method: u16,
    flags: u16,
    dos_time: u16,
    dos_date: u16,
    payload: Vec<u8>,
}

fn read_u16(bytes: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([bytes[off], bytes[off + 1]])
}

fn read_u32(bytes: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
}

/// Minimal PKZIP reader that validates local headers, central directory, and EOCD, returning
/// entries in archive order along with their decompressed payloads.
fn parse_zip(bytes: &[u8]) -> (Vec<String>, BTreeMap<String, ParsedZipEntry>) {
    assert!(bytes.len() >= 22, "zip shorter than EOCD");
    let eocd_off = bytes.len() - 22;
    assert_eq!(read_u32(bytes, eocd_off), 0x0605_4b50, "EOCD signature");
    let count = read_u16(bytes, eocd_off + 10) as usize;
    assert_eq!(read_u16(bytes, eocd_off + 8) as usize, count);
    let cd_size = read_u32(bytes, eocd_off + 12) as usize;
    let cd_off = read_u32(bytes, eocd_off + 16) as usize;
    assert_eq!(cd_off + cd_size, eocd_off);

    let mut order = Vec::with_capacity(count);
    let mut entries = BTreeMap::new();
    let mut pos = cd_off;
    for _ in 0..count {
        assert_eq!(read_u32(bytes, pos), 0x0201_4b50, "CD header signature");
        let flags = read_u16(bytes, pos + 8);
        let method = read_u16(bytes, pos + 10);
        let dos_time = read_u16(bytes, pos + 12);
        let dos_date = read_u16(bytes, pos + 14);
        let crc = read_u32(bytes, pos + 16);
        let comp_size = read_u32(bytes, pos + 20) as usize;
        let uncomp_size = read_u32(bytes, pos + 24) as usize;
        let name_len = read_u16(bytes, pos + 28) as usize;
        let extra_len = read_u16(bytes, pos + 30) as usize;
        let comment_len = read_u16(bytes, pos + 32) as usize;
        let local_off = read_u32(bytes, pos + 42) as usize;
        let name = std::str::from_utf8(&bytes[pos + 46..pos + 46 + name_len])
            .unwrap()
            .to_string();
        pos += 46 + name_len + extra_len + comment_len;

        assert_eq!(
            read_u32(bytes, local_off),
            0x0403_4b50,
            "local header signature for {name}"
        );
        assert_eq!(read_u16(bytes, local_off + 6), flags);
        assert_eq!(read_u16(bytes, local_off + 8), method);
        assert_eq!(read_u16(bytes, local_off + 10), dos_time);
        assert_eq!(read_u16(bytes, local_off + 12), dos_date);
        assert_eq!(read_u32(bytes, local_off + 14), crc);
        assert_eq!(read_u32(bytes, local_off + 18) as usize, comp_size);
        assert_eq!(read_u32(bytes, local_off + 22) as usize, uncomp_size);
        let local_name_len = read_u16(bytes, local_off + 26) as usize;
        let local_extra_len = read_u16(bytes, local_off + 28) as usize;
        let data_start = local_off + 30 + local_name_len + local_extra_len;
        let raw_payload = &bytes[data_start..data_start + comp_size];
        let payload = match method {
            0 => raw_payload.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec(raw_payload).unwrap(),
            other => panic!("unexpected compression method {other}"),
        };
        assert_eq!(payload.len(), uncomp_size);
        assert_eq!(crc32(&payload), crc);

        order.push(name.clone());
        entries.insert(
            name,
            ParsedZipEntry {
                method,
                flags,
                dos_time,
                dos_date,
                payload,
            },
        );
    }
    assert_eq!(pos, cd_off + cd_size);
    (order, entries)
}

fn verify_rfc1952_gz(gz_path: &Path, expected_raw: &[u8]) {
    let gz = fs::read(gz_path).unwrap();
    assert!(gz.len() >= 18, "gzip stream too short");
    assert!(
        gz.len() < expected_raw.len(),
        "sidecar {} should be strictly smaller than raw",
        gz_path.display()
    );
    assert_eq!(
        &gz[..10],
        &[0x1f, 0x8b, 0x08, 0x00, 0, 0, 0, 0, 0x00, 0x03],
        "RFC 1952 fixed header (mtime=0, OS=3)"
    );
    let deflated = &gz[10..gz.len() - 8];
    let inflated = miniz_oxide::inflate::decompress_to_vec(deflated).unwrap();
    assert_eq!(inflated, expected_raw);
    let trailer_crc = read_u32(&gz, gz.len() - 8);
    let trailer_isize = read_u32(&gz, gz.len() - 4);
    assert_eq!(trailer_crc, crc32(expected_raw));
    assert_eq!(trailer_isize, expected_raw.len() as u32);
}

#[test]
fn crc32_matches_standard_ieee_vector() {
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    assert_eq!(crc32(b""), 0);
}

#[test]
fn precompress_site_writes_deterministic_rfc1952_sidecars_and_skips_incompressible() {
    let dir = temp_dir("precompress");
    let site = dir.join("site");
    fs::create_dir_all(site.join("assets")).unwrap();
    fs::create_dir_all(site.join("videos")).unwrap();

    let wasm_bytes = b"\x00asm\x01\x00\x00\x00".repeat(200);
    let js_bytes = "export function start() { console.log('linterna'); }\n"
        .repeat(40)
        .into_bytes();
    let html_bytes = "<!doctype html><html><head><title>Game</title></head><body>"
        .repeat(20)
        .into_bytes();
    let css_bytes = "body { margin: 0; background: #000; }\n"
        .repeat(30)
        .into_bytes();
    let json_bytes = "{\"version\":\"1.2.3\",\"build\":7,\"items\":[\"a\",\"b\",\"c\"]}\n"
        .repeat(20)
        .into_bytes();
    let svg_bytes =
        "<svg xmlns=\"http://www.w3.org/2000/svg\"><rect width=\"10\" height=\"10\"/></svg>\n"
            .repeat(20)
            .into_bytes();
    let png_bytes = [0x89, b'P', b'N', b'G', 0, 0, 0, 0].repeat(100);
    let ogv_bytes = b"OggS\x00\x02".repeat(100);
    let tiny_json = b"{}".to_vec();

    fs::write(site.join("game_bg.wasm"), &wasm_bytes).unwrap();
    fs::write(site.join("game.js"), &js_bytes).unwrap();
    fs::write(site.join("index.html"), &html_bytes).unwrap();
    fs::write(site.join("assets/style.css"), &css_bytes).unwrap();
    fs::write(site.join("version.json"), &json_bytes).unwrap();
    fs::write(site.join("assets/icon.svg"), &svg_bytes).unwrap();
    fs::write(site.join("assets/logo.png"), &png_bytes).unwrap();
    fs::write(site.join("videos/intro.ogv"), &ogv_bytes).unwrap();
    fs::write(site.join("tiny.json"), &tiny_json).unwrap();

    precompress_site(&site).unwrap();

    verify_rfc1952_gz(&site.join("game_bg.wasm.gz"), &wasm_bytes);
    verify_rfc1952_gz(&site.join("game.js.gz"), &js_bytes);
    verify_rfc1952_gz(&site.join("index.html.gz"), &html_bytes);
    verify_rfc1952_gz(&site.join("assets/style.css.gz"), &css_bytes);
    verify_rfc1952_gz(&site.join("version.json.gz"), &json_bytes);
    verify_rfc1952_gz(&site.join("assets/icon.svg.gz"), &svg_bytes);

    assert!(!site.join("assets/logo.png.gz").exists());
    assert!(!site.join("videos/intro.ogv.gz").exists());
    assert!(!site.join("tiny.json.gz").exists());

    // Determinism & idempotency: running a second time produces identical bytes and no .gz.gz.
    let first_wasm_gz = fs::read(site.join("game_bg.wasm.gz")).unwrap();
    precompress_site(&site).unwrap();
    let second_wasm_gz = fs::read(site.join("game_bg.wasm.gz")).unwrap();
    assert_eq!(first_wasm_gz, second_wasm_gz);
    assert!(!site.join("game_bg.wasm.gz.gz").exists());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn write_site_zip_puts_index_at_root_preserves_nested_files_and_is_deterministic() {
    let dir = temp_dir("zip");
    let site = dir.join("site");
    fs::create_dir_all(site.join("videos")).unwrap();
    fs::create_dir_all(site.join("assets/sub")).unwrap();

    let index = "<!doctype html><html><head></head><body>Hello Linterna</body></html>"
        .repeat(10)
        .into_bytes();
    let video = b"OggS-clip-payload".to_vec();
    let empty = Vec::new();
    let nested = b"short".to_vec();

    fs::write(site.join("index.html"), &index).unwrap();
    fs::write(site.join("videos/intro.ogv"), &video).unwrap();
    fs::write(site.join("assets/sub/empty.bin"), &empty).unwrap();
    fs::write(site.join("assets/sub/tiny.txt"), &nested).unwrap();

    let zip_a = dir.join("out/a.zip");
    let zip_b = dir.join("out/b.zip");
    write_site_zip(&site, &zip_a).unwrap();
    write_site_zip(&site, &zip_b).unwrap();

    let bytes_a = fs::read(&zip_a).unwrap();
    let bytes_b = fs::read(&zip_b).unwrap();
    assert_eq!(bytes_a, bytes_b, "zip archive must be byte-identical");

    let (order, entries) = parse_zip(&bytes_a);
    assert_eq!(
        order,
        vec![
            "assets/sub/empty.bin",
            "assets/sub/tiny.txt",
            "index.html",
            "videos/intro.ogv",
        ]
    );
    assert_eq!(entries["index.html"].payload, index);
    assert_eq!(entries["index.html"].method, 8, "compressible uses deflate");
    assert_eq!(entries["videos/intro.ogv"].payload, video);
    assert_eq!(entries["assets/sub/empty.bin"].payload, empty);
    assert_eq!(
        entries["assets/sub/empty.bin"].method, 0,
        "empty file uses stored"
    );
    assert_eq!(entries["assets/sub/tiny.txt"].payload, nested);
    for entry in entries.values() {
        assert_eq!(entry.flags, 0x0800, "UTF-8 flag set");
        assert_eq!(entry.dos_time, 0x0000, "fixed DOS time 00:00:00");
        assert_eq!(entry.dos_date, 0x0021, "fixed DOS date 1980-01-01");
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn apply_portal_handles_all_portals_idempotently_and_without_head() {
    let dir = temp_dir("portals");
    let release = sample_release();
    let base_html = "<!doctype html><html><head><title>Game</title></head><body></body></html>";

    // itch: leaves site untouched
    let itch = dir.join("itch");
    fs::create_dir_all(&itch).unwrap();
    fs::write(itch.join("index.html"), base_html).unwrap();
    apply_portal(&itch, "itch", &release).unwrap();
    assert_eq!(
        fs::read_to_string(itch.join("index.html")).unwrap(),
        base_html
    );
    assert!(!itch.join("discord-activity.json").exists());

    // discord: writes discord-activity.json and CSP-safe metadata before </head>
    let discord = dir.join("discord");
    fs::create_dir_all(&discord).unwrap();
    fs::write(discord.join("index.html"), base_html).unwrap();
    apply_portal(&discord, "discord", &release).unwrap();
    let activity: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(discord.join("discord-activity.json")).unwrap())
            .unwrap();
    assert_eq!(activity["version"], "1.2.3");
    assert_eq!(activity["build"], 7);
    assert_eq!(activity["entry"], "index.html");
    let discord_html = fs::read_to_string(discord.join("index.html")).unwrap();
    assert!(discord_html.contains("window.linternaPortal = { name: \"discord\" }"));
    assert!(!discord_html.contains("<script src="));
    assert!(
        discord_html.find("window.linternaPortal").unwrap() < discord_html.find("</head>").unwrap()
    );
    // Idempotent second call
    apply_portal(&discord, "discord", &release).unwrap();
    assert_eq!(
        fs::read_to_string(discord.join("index.html")).unwrap(),
        discord_html
    );

    // poki: injects Poki SDK script + lifecycle helper idempotently
    let poki = dir.join("poki");
    fs::create_dir_all(&poki).unwrap();
    fs::write(poki.join("index.html"), base_html).unwrap();
    apply_portal(&poki, "poki", &release).unwrap();
    let poki_html = fs::read_to_string(poki.join("index.html")).unwrap();
    assert!(poki_html.contains("https://game-cdn.poki.com/scripts/v2/poki-sdk.js"));
    assert!(poki_html.contains("gameplayStart"));
    assert!(poki_html.contains("gameplayStop"));
    assert!(poki_html.contains("happyTime"));
    assert!(poki_html.find("poki-sdk.js").unwrap() < poki_html.find("</head>").unwrap());
    apply_portal(&poki, "poki", &release).unwrap();
    assert_eq!(
        fs::read_to_string(poki.join("index.html")).unwrap(),
        poki_html
    );

    // crazygames: injects CrazyGames SDK v3 script + lifecycle helper idempotently
    let crazy = dir.join("crazygames");
    fs::create_dir_all(&crazy).unwrap();
    fs::write(crazy.join("index.html"), base_html).unwrap();
    apply_portal(&crazy, "crazygames", &release).unwrap();
    let crazy_html = fs::read_to_string(crazy.join("index.html")).unwrap();
    assert!(crazy_html.contains("https://sdk.crazygames.com/crazygames-sdk-v3.js"));
    assert!(crazy_html.contains("gameplayStart"));
    assert!(crazy_html.contains("gameplayStop"));
    assert!(crazy_html.contains("happyTime"));
    assert!(crazy_html.find("crazygames-sdk-v3.js").unwrap() < crazy_html.find("</head>").unwrap());
    apply_portal(&crazy, "crazygames", &release).unwrap();
    assert_eq!(
        fs::read_to_string(crazy.join("index.html")).unwrap(),
        crazy_html
    );

    // Fallback when </head> is absent: prepends at start of file
    let no_head = dir.join("no-head");
    fs::create_dir_all(&no_head).unwrap();
    let bare = "<canvas id=\"game\"></canvas>";
    fs::write(no_head.join("index.html"), bare).unwrap();
    apply_portal(&no_head, "discord", &release).unwrap();
    let updated = fs::read_to_string(no_head.join("index.html")).unwrap();
    assert!(updated.contains("window.linternaPortal = { name: \"discord\" }"));
    assert!(updated.ends_with(bare));

    // Invalid portal fails cleanly
    assert!(apply_portal(&no_head, "steam", &release).is_err());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn package_site_wires_portal_precompress_and_zip_artifacts() {
    let release = sample_release();

    // web_portal = "itch" emits -web-itch.zip even without web_zip = true
    let itch_game = game_with_metadata("pkg-itch", "web_portal = \"itch\"\n");
    let itch_out = itch_game.root.join("out");
    let itch_site = itch_out.join("site");
    fs::create_dir_all(&itch_site).unwrap();
    fs::write(itch_site.join("index.html"), "<html><head></head></html>").unwrap();
    let itch_artifacts = package_site(&itch_game, &release, &itch_site, &itch_out).unwrap();
    assert_eq!(itch_artifacts.len(), 2);
    assert_eq!(itch_artifacts[0].kind, "site");
    assert_eq!(itch_artifacts[1].kind, "zip");
    assert_eq!(itch_artifacts[1].signing, Signing::NotNeeded);
    assert_eq!(
        itch_artifacts[1].path,
        PathBuf::from("CoinRush-1.2.3-7-web-itch.zip")
    );
    assert!(itch_out.join(&itch_artifacts[1].path).is_file());
    let _ = fs::remove_dir_all(&itch_game.root);

    // web_portal = "poki" + web_precompress = true injects SDK, writes .gz, and emits -web-poki.zip
    let poki_game = game_with_metadata(
        "pkg-poki",
        "web_portal = \"poki\"\nweb_precompress = true\n",
    );
    let poki_out = poki_game.root.join("out");
    let poki_site = poki_out.join("site");
    fs::create_dir_all(&poki_site).unwrap();
    fs::write(
        poki_site.join("index.html"),
        "<!doctype html><html><head><title>Coin Rush</title></head><body></body></html>",
    )
    .unwrap();
    let poki_artifacts = package_site(&poki_game, &release, &poki_site, &poki_out).unwrap();
    assert_eq!(poki_artifacts.len(), 2);
    assert_eq!(
        poki_artifacts[1].path,
        PathBuf::from("CoinRush-1.2.3-7-web-poki.zip")
    );
    assert!(poki_site.join("index.html.gz").is_file());
    let zip_bytes = fs::read(poki_out.join(&poki_artifacts[1].path)).unwrap();
    let (_, entries) = parse_zip(&zip_bytes);
    let zipped_html = std::str::from_utf8(&entries["index.html"].payload).unwrap();
    assert!(zipped_html.contains("poki-sdk.js"));
    assert!(entries.contains_key("index.html.gz"));
    let _ = fs::remove_dir_all(&poki_game.root);

    // web_zip = true alone emits -web.zip
    let zip_game = game_with_metadata("pkg-zip", "web_zip = true\n");
    let zip_out = zip_game.root.join("out");
    let zip_site = zip_out.join("site");
    fs::create_dir_all(&zip_site).unwrap();
    fs::write(zip_site.join("index.html"), "<p>ok</p>").unwrap();
    let zip_artifacts = package_site(&zip_game, &release, &zip_site, &zip_out).unwrap();
    assert_eq!(zip_artifacts.len(), 2);
    assert_eq!(
        zip_artifacts[1].path,
        PathBuf::from("CoinRush-1.2.3-7-web.zip")
    );
    let _ = fs::remove_dir_all(&zip_game.root);

    // web_portal = "discord" without web_zip emits only site
    let disc_game = game_with_metadata("pkg-discord", "web_portal = \"discord\"\n");
    let disc_out = disc_game.root.join("out");
    let disc_site = disc_out.join("site");
    fs::create_dir_all(&disc_site).unwrap();
    fs::write(disc_site.join("index.html"), "<head></head>").unwrap();
    let disc_artifacts = package_site(&disc_game, &release, &disc_site, &disc_out).unwrap();
    assert_eq!(disc_artifacts.len(), 1);
    assert_eq!(disc_artifacts[0].kind, "site");
    assert!(disc_site.join("discord-activity.json").is_file());
    let _ = fs::remove_dir_all(&disc_game.root);
}

#[test]
fn needs_and_prepare_reject_invalid_settings_and_conformance_passes_when_valid() {
    let cases = [
        (
            "bad-precompress",
            "web_precompress = \"yes\"\n",
            "web_precompress",
        ),
        ("bad-zip", "web_zip = 1\n", "web_zip"),
        ("bad-portal-val", "web_portal = \"steam\"\n", "web_portal"),
        ("bad-portal-type", "web_portal = true\n", "web_portal"),
    ];
    for (label, toml, key) in cases {
        let game = game_with_metadata(label, toml);
        let release = game.release(false).unwrap();
        let needs = Web.needs(&game, &release);
        assert!(
            needs
                .iter()
                .any(|n| n.what.contains(key) && !n.fix.is_empty()),
            "expected need mentioning {key}, got {needs:?}"
        );
        let err = Web.prepare(&game, &release).unwrap_err();
        assert!(
            err.to_string().contains(key),
            "expected prepare error mentioning {key}, got {err:#}"
        );
        let _ = fs::remove_dir_all(&game.root);
    }

    let valid = game_with_metadata(
        "valid-conformance",
        "web_precompress = true\nweb_zip = true\nweb_portal = \"poki\"\n",
    );
    conformance::check(&Web, &valid).unwrap();
    let _ = fs::remove_dir_all(&valid.root);
}
