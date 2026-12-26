//! Tests for optional Authenticode signing (`windows_sign`), Unicode NSIS installer
//! (`windows_installer`), and `steam_app_id` packaging.

use build_windows::signing::{DEFAULT_TIMESTAMP_URL, parse_signing_properties, project_dir};
use build_windows::{Tools, Windows};
use builders::{Builder, GameInfo, Signing, conformance};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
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
printf 'MZ-UNSIGNED-%s' "$target" > "$exe"
printf '{"reason":"compiler-artifact","target":{"name":"coin_rush","kind":["bin"]},"executable":"%s"}\n' "$exe"
"#;

/// Mock `osslsigncode` that records every invocation and appends `-OSSL-SIGNED` to `-out`.
const MOCK_OSSLSIGNCODE: &str = r#"#!/bin/sh
set -eu
here=$(dirname "$0")
printf '%s\n' "$*" >> "$here/ossl_calls.txt"
in_file=""
out_file=""
prev=""
for arg in "$@"; do
    if [ "$prev" = "-in" ]; then in_file="$arg"; fi
    if [ "$prev" = "-out" ]; then out_file="$arg"; fi
    prev="$arg"
done
cp "$in_file" "$out_file"
printf -- '-OSSL-SIGNED' >> "$out_file"
"#;

/// Mock `signtool` that records every invocation and appends `-SIGNTOOL-SIGNED` in-place.
const MOCK_SIGNTOOL: &str = r#"#!/bin/sh
set -eu
here=$(dirname "$0")
printf '%s\n' "$*" >> "$here/signtool_calls.txt"
last=""
for arg in "$@"; do last="$arg"; done
printf -- '-SIGNTOOL-SIGNED' >> "$last"
"#;

/// Mock `makensis` that records the `.nsi` script path, parses `OutFile "..."`, and writes it.
const MOCK_MAKENSIS: &str = r#"#!/bin/sh
set -eu
here=$(dirname "$0")
nsi="$1"
printf '%s\n' "$nsi" >> "$here/makensis_calls.txt"
outfile=$(sed -n 's/^OutFile "\(.*\)"$/\1/p' "$nsi")
mkdir -p "$(dirname "$outfile")"
printf 'NSIS-SETUP-PAYLOAD' > "$outfile"
"#;

fn sample_game(label: &str, settings: &str) -> GameInfo {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "build-win-pp2-{}-{}-{n}",
        std::process::id(),
        label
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

fn make_exec(path: &Path, body: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
    let status = Command::new("chmod").arg("+x").arg(path).status().unwrap();
    assert!(status.success());
}

fn read_u16(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}

fn read_u32(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

fn read_zip_entries(path: &Path) -> BTreeMap<String, Vec<u8>> {
    let bytes = std::fs::read(path).unwrap();
    let eocd = bytes.len() - 22;
    let count = read_u16(&bytes, eocd + 10) as usize;
    let mut cd = read_u32(&bytes, eocd + 16) as usize;
    let mut out = BTreeMap::new();
    for _ in 0..count {
        let method = read_u16(&bytes, cd + 10);
        let comp = read_u32(&bytes, cd + 20) as usize;
        let nlen = read_u16(&bytes, cd + 28) as usize;
        let elen = read_u16(&bytes, cd + 30) as usize;
        let clen = read_u16(&bytes, cd + 32) as usize;
        let loff = read_u32(&bytes, cd + 42) as usize;
        let name = std::str::from_utf8(&bytes[cd + 46..cd + 46 + nlen])
            .unwrap()
            .to_string();
        cd += 46 + nlen + elen + clen;
        let start =
            loff + 30 + read_u16(&bytes, loff + 26) as usize + read_u16(&bytes, loff + 28) as usize;
        let raw = &bytes[start..start + comp];
        let data = match method {
            0 => raw.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec(raw).unwrap(),
            other => panic!("unexpected method {other}"),
        };
        out.insert(name, data);
    }
    out
}

#[test]
fn signing_prepare_is_idempotent_conforms_and_noop_when_disabled() {
    let unsigned_game = sample_game("sign-off", "");
    let builder = Windows::with_tools(Tools {
        host_os: "windows",
        cargo: "cargo".into(),
        cargo_xwin: "cargo-xwin".into(),
        llvm_bin: None,
        target_installed: Some(|_, _| true),
    });
    conformance::check(&builder, &unsigned_game).unwrap();
    assert!(
        !project_dir(&unsigned_game).exists(),
        "windows_sign = false must write nothing in windows/"
    );
    let _ = std::fs::remove_dir_all(&unsigned_game.root);

    let signed_game = sample_game("sign-on", "windows_sign = true\n");
    conformance::check(&builder, &signed_game).unwrap();
    let dir = project_dir(&signed_game);
    assert_eq!(
        std::fs::read_to_string(dir.join(".gitignore")).unwrap(),
        "signing.properties\n"
    );
    let example = std::fs::read_to_string(dir.join("signing.properties.example")).unwrap();
    assert!(example.contains("certificate="));
    assert!(example.contains("timestamp_url="));
    assert!(example.contains("password_env="));
    let _ = std::fs::remove_dir_all(&signed_game.root);
}

#[test]
fn signing_properties_parser_validates_keys_and_forbids_plaintext_passwords() {
    let game = sample_game("props-parse", "");
    let p = game.root.join("signing.properties");

    std::fs::write(&p, "# comment\ncertificate=/certs/app.pfx\n").unwrap();
    let parsed = parse_signing_properties(&p).unwrap();
    assert_eq!(parsed.certificate, PathBuf::from("/certs/app.pfx"));
    assert_eq!(parsed.timestamp_url, DEFAULT_TIMESTAMP_URL);
    assert_eq!(parsed.password_env, None);

    std::fs::write(
        &p,
        "certificate=/certs/app.pfx\ntimestamp_url=http://ts.example\npassword_env=CERT_PW\n",
    )
    .unwrap();
    let parsed = parse_signing_properties(&p).unwrap();
    assert_eq!(parsed.timestamp_url, "http://ts.example");
    assert_eq!(parsed.password_env.as_deref(), Some("CERT_PW"));

    for bad in [
        "timestamp_url=http://ts.example\n",
        "certificate=/certs/app.pfx\npassword=secret\n",
        "certificate=/certs/app.pfx\nunknown=1\n",
        "certificate=\n",
        "certificate=/certs/app.pfx\npassword_env=BAD VAR\n",
    ] {
        std::fs::write(&p, bad).unwrap();
        assert!(
            parse_signing_properties(&p).is_err(),
            "expected error for: {bad}"
        );
    }
    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn signing_and_nsis_needs_check_tools_and_properties() {
    let game = sample_game(
        "needs-check",
        "windows_sign = true\nwindows_installer = \"both\"\n",
    );
    let missing_signer = game.root.join("target/missing/signer");
    let missing_nsis = game.root.join("target/missing/makensis");
    let builder = Windows::with_tools(Tools {
        host_os: "macos",
        cargo: "cargo".into(),
        cargo_xwin: game.root.join("target/tools/cargo-xwin"),
        llvm_bin: Some(game.root.join("target/llvm/bin")),
        target_installed: Some(|_, _| true),
    })
    .with_signer(&missing_signer)
    .with_makensis(&missing_nsis);

    std::fs::create_dir_all(game.root.join("target/tools")).unwrap();
    std::fs::write(game.root.join("target/tools/cargo-xwin"), "").unwrap();
    std::fs::create_dir_all(game.root.join("target/llvm/bin")).unwrap();
    std::fs::write(game.root.join("target/llvm/bin/clang-cl"), "").unwrap();
    std::fs::write(game.root.join("target/llvm/bin/lld-link"), "").unwrap();

    // Signed release needs osslsigncode, signing.properties, and makensis.
    let signed_needs = builder.needs(&game, &game.release(true).unwrap());
    assert!(signed_needs.iter().any(|n| n.what.contains("osslsigncode")));
    assert!(
        signed_needs
            .iter()
            .any(|n| n.what.contains("signing.properties"))
    );
    assert!(signed_needs.iter().any(|n| n.what.contains("makensis")));

    // Unsigned release needs makensis, NOT signer or signing.properties.
    let unsigned_needs = builder.needs(&game, &game.release(false).unwrap());
    assert!(
        !unsigned_needs
            .iter()
            .any(|n| n.what.contains("osslsigncode"))
    );
    assert!(
        !unsigned_needs
            .iter()
            .any(|n| n.what.contains("signing.properties"))
    );
    assert!(unsigned_needs.iter().any(|n| n.what.contains("makensis")));

    // Windows host checks signtool instead of osslsigncode.
    let win_builder = Windows::with_tools(Tools {
        host_os: "windows",
        cargo: "cargo".into(),
        cargo_xwin: "cargo-xwin".into(),
        llvm_bin: None,
        target_installed: Some(|_, _| true),
    })
    .with_signer(&missing_signer)
    .with_makensis(&missing_nsis);
    let win_needs = win_builder.needs(&game, &game.release(true).unwrap());
    assert!(win_needs.iter().any(|n| n.what.contains("signtool")));

    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn signs_with_osslsigncode_and_signtool_and_respects_unsigned_flag() {
    if !cfg!(unix) {
        return;
    }
    if std::env::var_os("LINTERNA_WIN_SIGN_TEST_PW").is_none() {
        let status = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "signs_with_osslsigncode_and_signtool_and_respects_unsigned_flag",
            ])
            .env("LINTERNA_WIN_SIGN_TEST_PW", "top-secret-pw")
            .status()
            .unwrap();
        assert!(status.success(), "child signing test failed");
        return;
    }

    let game = sample_game("sign-e2e", "windows_sign = true\nsteam_app_id = 480\n");
    let tools_dir = game.root.join("target/mock-tools");
    let mock_cargo = tools_dir.join("cargo");
    let mock_ossl = tools_dir.join("osslsigncode");
    let mock_signtool = tools_dir.join("signtool");
    make_exec(&mock_cargo, MOCK_CARGO);
    make_exec(&mock_ossl, MOCK_OSSLSIGNCODE);
    make_exec(&mock_signtool, MOCK_SIGNTOOL);

    let props_dir = project_dir(&game);
    std::fs::create_dir_all(&props_dir).unwrap();
    std::fs::write(
        props_dir.join("signing.properties"),
        "certificate=/fake/cert.pfx\ntimestamp_url=http://ts.test\npassword_env=LINTERNA_WIN_SIGN_TEST_PW\n",
    )
    .unwrap();

    // 1) Cross-host osslsigncode signing
    let ossl_builder = Windows::with_tools(Tools {
        host_os: "macos",
        cargo: mock_cargo.clone(),
        cargo_xwin: "cargo-xwin".into(),
        llvm_bin: None,
        target_installed: Some(|_, _| true),
    })
    .with_signer(&mock_ossl);
    let out1 = game.root.join("out-ossl");
    std::fs::create_dir_all(&out1).unwrap();
    let arts = ossl_builder
        .build(&game, &game.release(true).unwrap(), &out1)
        .unwrap();
    assert_eq!(arts.len(), 1);
    assert_eq!(arts[0].signing, Signing::Signed);
    let zip1 = read_zip_entries(&out1.join(&arts[0].path));
    assert_eq!(
        zip1.get("CoinRush-1.0.0-1-windows-x86_64/coin_rush.exe")
            .unwrap(),
        b"MZ-UNSIGNED-x86_64-pc-windows-msvc-OSSL-SIGNED"
    );
    assert_eq!(
        zip1.get("CoinRush-1.0.0-1-windows-x86_64/steam_appid.txt")
            .unwrap(),
        b"480\n"
    );
    let ossl_log = std::fs::read_to_string(tools_dir.join("ossl_calls.txt")).unwrap();
    assert!(ossl_log.contains("-pkcs12 /fake/cert.pfx"), "{ossl_log}");
    assert!(ossl_log.contains("-ts http://ts.test"), "{ossl_log}");
    assert!(ossl_log.contains("-pass top-secret-pw"), "{ossl_log}");

    // 2) Native Windows signtool signing
    let win_builder = Windows::with_tools(Tools {
        host_os: "windows",
        cargo: mock_cargo.clone(),
        cargo_xwin: "cargo-xwin".into(),
        llvm_bin: None,
        target_installed: Some(|_, _| true),
    })
    .with_signer(&mock_signtool);
    let out2 = game.root.join("out-signtool");
    std::fs::create_dir_all(&out2).unwrap();
    let arts2 = win_builder
        .build(&game, &game.release(true).unwrap(), &out2)
        .unwrap();
    assert_eq!(arts2[0].signing, Signing::Signed);
    let zip2 = read_zip_entries(&out2.join(&arts2[0].path));
    assert_eq!(
        zip2.get("CoinRush-1.0.0-1-windows-x86_64/coin_rush.exe")
            .unwrap(),
        b"MZ-UNSIGNED-x86_64-pc-windows-msvc-SIGNTOOL-SIGNED"
    );
    let st_log = std::fs::read_to_string(tools_dir.join("signtool_calls.txt")).unwrap();
    assert!(st_log.contains("/fd SHA256"), "{st_log}");
    assert!(st_log.contains("/f /fake/cert.pfx"), "{st_log}");
    assert!(st_log.contains("/p top-secret-pw"), "{st_log}");

    // 3) --unsigned skips signing and reports Signing::Unsigned
    let out3 = game.root.join("out-unsigned");
    std::fs::create_dir_all(&out3).unwrap();
    let arts3 = win_builder
        .build(&game, &game.release(false).unwrap(), &out3)
        .unwrap();
    assert_eq!(arts3[0].signing, Signing::Unsigned);
    let zip3 = read_zip_entries(&out3.join(&arts3[0].path));
    assert_eq!(
        zip3.get("CoinRush-1.0.0-1-windows-x86_64/coin_rush.exe")
            .unwrap(),
        b"MZ-UNSIGNED-x86_64-pc-windows-msvc"
    );

    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn builds_nsis_and_both_installers_with_signing_icon_videos_and_steam_app_id() {
    if !cfg!(unix) {
        return;
    }
    let game = sample_game(
        "nsis-both",
        "windows_installer = \"both\"\nwindows_sign = true\nwindows_company = \"Linterna Co\"\nwindows_icon = \"app.ico\"\nsteam_app_id = 12345\n",
    );
    // Write a minimal valid 1-entry .ico (40-byte DIB header)
    let mut ico = vec![0, 0, 1, 0, 1, 0, 16, 16, 0, 0, 1, 0, 32, 0];
    ico.extend_from_slice(&40u32.to_le_bytes());
    ico.extend_from_slice(&22u32.to_le_bytes());
    ico.extend_from_slice(&40u32.to_le_bytes());
    ico.resize(22 + 40, 0);
    std::fs::write(game.dir.join("app.ico"), ico).unwrap();

    // Add a video asset
    std::fs::create_dir_all(game.dir.join("videos")).unwrap();
    std::fs::write(game.dir.join("videos/intro.ogv"), b"OGG-VIDEO").unwrap();
    std::fs::write(
        game.dir.join("assets.json"),
        r#"{"images":{},"videos":{"intro":{"path":"intro.ogv","license":"CC0-1.0","attribution":"x"}}}"#,
    )
    .unwrap();

    let props_dir = project_dir(&game);
    std::fs::create_dir_all(&props_dir).unwrap();
    std::fs::write(
        props_dir.join("signing.properties"),
        "certificate=/fake/c.pfx\n",
    )
    .unwrap();

    let tools_dir = game.root.join("target/mock-tools");
    let mock_cargo = tools_dir.join("cargo");
    let mock_ossl = tools_dir.join("osslsigncode");
    let mock_nsis = tools_dir.join("makensis");
    make_exec(&mock_cargo, MOCK_CARGO);
    make_exec(&mock_ossl, MOCK_OSSLSIGNCODE);
    make_exec(&mock_nsis, MOCK_MAKENSIS);

    let builder = Windows::with_tools(Tools {
        host_os: "macos",
        cargo: mock_cargo.clone(),
        cargo_xwin: "cargo-xwin".into(),
        llvm_bin: None,
        target_installed: Some(|_, _| true),
    })
    .with_signer(&mock_ossl)
    .with_makensis(&mock_nsis);

    let out = game.root.join("out-both");
    std::fs::create_dir_all(&out).unwrap();
    let arts = builder
        .build(&game, &game.release(true).unwrap(), &out)
        .unwrap();
    assert_eq!(arts.len(), 2);
    assert_eq!(arts[0].kind, "zip");
    assert_eq!(arts[0].signing, Signing::Signed);
    assert_eq!(
        arts[1].path,
        PathBuf::from("CoinRush-1.0.0-1-windows-x86_64-setup.exe")
    );
    assert_eq!(arts[1].kind, "exe");
    assert_eq!(arts[1].signing, Signing::Signed);
    assert_eq!(
        std::fs::read(out.join(&arts[1].path)).unwrap(),
        b"NSIS-SETUP-PAYLOAD-OSSL-SIGNED"
    );

    let nsi_path = game
        .root
        .join("target/linterna-windows-nsis/CoinRush-1.0.0-1-windows-x86_64.nsi");
    let nsi = std::fs::read_to_string(&nsi_path).unwrap();
    assert!(nsi.contains("Unicode True"), "{nsi}");
    assert!(
        nsi.contains("CreateShortCut \"$SMPROGRAMS\\Coin Rush\\Coin Rush.lnk\""),
        "{nsi}"
    );
    assert!(
        nsi.contains("CreateShortCut \"$DESKTOP\\Coin Rush.lnk\""),
        "{nsi}"
    );
    assert!(nsi.contains("\"DisplayName\" \"Coin Rush\""), "{nsi}");
    assert!(nsi.contains("\"DisplayVersion\" \"1.0.0\""), "{nsi}");
    assert!(nsi.contains("\"Publisher\" \"Linterna Co\""), "{nsi}");
    assert!(nsi.contains("steam_appid.txt"), "{nsi}");
    assert!(nsi.contains("File /r \"${STAGE}/videos\""), "{nsi}");
    assert!(
        nsi.contains("Icon \"") && nsi.contains("app.ico\""),
        "{nsi}"
    );

    // Verify "nsis" mode produces ONLY the setup.exe artifact (no .zip)
    let nsis_only = sample_game("nsis-only", "windows_installer = \"nsis\"\n");
    let out_nsis = nsis_only.root.join("out");
    std::fs::create_dir_all(&out_nsis).unwrap();
    let nsis_builder = Windows::with_tools(Tools {
        host_os: "windows",
        cargo: mock_cargo,
        cargo_xwin: "cargo-xwin".into(),
        llvm_bin: None,
        target_installed: Some(|_, _| true),
    })
    .with_makensis(&mock_nsis);
    let arts_only = nsis_builder
        .build(&nsis_only, &nsis_only.release(false).unwrap(), &out_nsis)
        .unwrap();
    assert_eq!(arts_only.len(), 1);
    assert_eq!(arts_only[0].kind, "exe");
    assert_eq!(arts_only[0].signing, Signing::NotNeeded);

    let _ = std::fs::remove_dir_all(&game.root);
    let _ = std::fs::remove_dir_all(&nsis_only.root);
}

#[test]
fn rejects_invalid_signing_installer_and_steam_app_id_metadata() {
    let builder = Windows::with_tools(Tools {
        host_os: "windows",
        cargo: "cargo".into(),
        cargo_xwin: "cargo-xwin".into(),
        llvm_bin: None,
        target_installed: Some(|_, _| true),
    });
    for (label, setting, key) in [
        ("bad-sign", "windows_sign = \"yes\"\n", "windows_sign"),
        (
            "bad-inst",
            "windows_installer = \"msi\"\n",
            "windows_installer",
        ),
        ("zero-steam", "steam_app_id = 0\n", "steam_app_id"),
        ("neg-steam", "steam_app_id = -5\n", "steam_app_id"),
        ("str-steam", "steam_app_id = \"480\"\n", "steam_app_id"),
        ("big-steam", "steam_app_id = 5000000000\n", "steam_app_id"),
    ] {
        let game = sample_game(label, setting);
        let rel = game.release(false).unwrap();
        assert!(
            builder
                .needs(&game, &rel)
                .iter()
                .any(|n| n.what.contains(key)),
            "{label}: expected need for {key}"
        );
        assert!(
            builder
                .prepare(&game, &rel)
                .unwrap_err()
                .to_string()
                .contains(key),
            "{label}: expected prepare error for {key}"
        );
        let _ = std::fs::remove_dir_all(&game.root);
    }
}
