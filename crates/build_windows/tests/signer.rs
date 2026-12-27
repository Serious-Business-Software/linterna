//! A Windows release is signed, and the certificate's password is seen by nobody but the signer.

use build_windows::signing::project_dir;
use build_windows::{Tools, Windows};
use builders::{Builder, GameInfo, Signing, conformance};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

const PASSWORD: &str = "hunter2 & 'co'";
const VARIABLE: &str = "LINTERNA_TEST_PFX_PASSWORD";

const CARGO: &str = r#"#!/bin/sh
exe="$PWD/target/coin_rush.exe"
printf 'PROGRAM' > "$exe"
printf '{"reason":"compiler-artifact","target":{"name":"coin_rush","kind":["bin"]},"executable":"%s"}\n' "$exe"
"#;

/// Notes how it was called and what it found in the password file, then signs.
const OSSLSIGNCODE: &str = r#"#!/bin/sh
set -eu
here=$(dirname "$0")
printf '%s\n' "$*" >> "$here/calls.txt"
while [ $# -gt 0 ]; do
    case "$1" in
        -in) in="$2" ;;
        -out) out="$2" ;;
        -readpass) pass="$2" ;;
    esac
    shift
done
if [ -n "${pass:-}" ]; then
    ls -l "$pass" | cut -c1-10 > "$here/mode.txt"
    cp "$pass" "$here/password.txt"
    printf '%s' "$pass" > "$here/where.txt"
fi
if [ -e "$here/fail" ]; then
    printf 'cannot open it with %s\n' "$(cat "$pass")"
    printf 'tried %s\n' "$(cat "$pass")" >&2
    exit 1
fi
{ cat "$in"; printf ' SIGNED'; } > "$out"
"#;

const SIGNTOOL: &str = r#"#!/bin/sh
printf '%s\n' "$*" >> "$(dirname "$0")/calls.txt"
for last; do :; done
printf ' SIGNED' >> "$last"
"#;

struct Fixture {
    game: GameInfo,
    tools: PathBuf,
}

impl Fixture {
    fn new(properties: &str) -> Fixture {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("build-windows-signer-{}-{number}", std::process::id());
        let root = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&root);
        let game = conformance::sample_game(&root).unwrap();
        let manifest = game.dir.join("Cargo.toml");
        let text = std::fs::read_to_string(&manifest).unwrap();
        let text = format!("{text}\n[package.metadata.linterna]\nwindows_sign = true\n");
        std::fs::write(&manifest, text).unwrap();
        let game = GameInfo::load(&root, "coin_rush").unwrap();
        let tools = root.join("target/tools");
        std::fs::create_dir_all(&tools).unwrap();
        for (name, body) in [
            ("cargo", CARGO),
            ("osslsigncode", OSSLSIGNCODE),
            ("signtool", SIGNTOOL),
        ] {
            std::fs::write(tools.join(name), body).unwrap();
            let done = Command::new("chmod")
                .arg("+x")
                .arg(tools.join(name))
                .status();
            assert!(done.unwrap().success());
        }
        std::fs::create_dir_all(project_dir(&game)).unwrap();
        std::fs::write(project_dir(&game).join("app.pfx"), "").unwrap();
        std::fs::write(project_dir(&game).join("signing.properties"), properties).unwrap();
        Fixture { game, tools }
    }

    fn builder(&self, host_os: &'static str) -> Windows {
        let signer = if host_os == "windows" {
            "signtool"
        } else {
            "osslsigncode"
        };
        Windows::with_tools(Tools {
            host_os,
            cargo: self.tools.join("cargo"),
            cargo_xwin: "cargo-xwin".into(),
            llvm_bin: None,
            target_installed: Some(|_, _| true),
        })
        .with_signer(self.tools.join(signer))
    }

    /// Builds a release, and returns whether it is signed or what went wrong.
    fn build(&self, host_os: &'static str, signed: bool) -> Result<Signing, String> {
        let out = self.game.root.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let release = self.game.release(signed).unwrap();
        let built = self.builder(host_os).build(&self.game, &release, &out);
        built.map(|a| a[0].signing).map_err(|e| format!("{e:#}"))
    }

    /// The needs that are about signing.
    fn needs(&self, host_os: &'static str) -> Vec<String> {
        let release = self.game.release(true).unwrap();
        let needs = self.builder(host_os).needs(&self.game, &release);
        let ours = needs
            .into_iter()
            .map(|n| n.what)
            .filter(|w| w.contains("sign"));
        ours.collect()
    }

    fn noted(&self, file: &str) -> String {
        std::fs::read_to_string(self.tools.join(file)).unwrap_or_default()
    }

    /// The program as it was signed, before it went into the archive.
    fn program(&self) -> String {
        let folder = self.game.root.join("target/linterna-windows-sign");
        let mut files = std::fs::read_dir(folder)
            .unwrap()
            .map(|f| f.unwrap().path());
        let program = std::fs::read_to_string(files.next().unwrap()).unwrap();
        assert_eq!(files.next(), None, "something is left behind");
        program
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.game.root);
    }
}

/// Runs the test again in a process that has the password in its environment. True in that process.
fn with_password(test: &str) -> bool {
    if std::env::var_os(VARIABLE).is_some() {
        return true;
    }
    let mut again = Command::new(std::env::current_exe().unwrap());
    let done = again
        .args(["--exact", test])
        .env(VARIABLE, PASSWORD)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&done.stdout).into_owned();
    assert!(done.status.success() && said.contains("1 passed"), "{said}");
    false
}

fn with_file() -> String {
    format!("certificate=app.pfx\npassword_env={VARIABLE}\ntimestamp_url=http://time.example\n")
}

#[test]
fn osslsigncode_gets_the_password_in_a_private_file_that_is_gone_afterwards() {
    if !cfg!(unix)
        || !with_password(
            "osslsigncode_gets_the_password_in_a_private_file_that_is_gone_afterwards",
        )
    {
        return;
    }
    let fixture = Fixture::new(&with_file());
    assert_eq!(fixture.needs("macos"), [""; 0]);
    assert_eq!(fixture.build("macos", true), Ok(Signing::Signed));
    assert_eq!(fixture.program(), "PROGRAM SIGNED");
    let calls = fixture.noted("calls.txt");
    let certificate = project_dir(&fixture.game).join("app.pfx");
    assert!(
        calls.contains(&format!("-pkcs12 {}", certificate.display())),
        "{calls}"
    );
    assert!(calls.contains("-ts http://time.example"), "{calls}");
    assert!(!calls.contains("hunter2"), "{calls}");
    assert_eq!(fixture.noted("password.txt"), PASSWORD);
    assert_eq!(fixture.noted("mode.txt"), "-rw-------\n");
    let file = fixture.noted("where.txt");
    assert!(!file.is_empty() && !Path::new(&file).exists(), "{file}");
}

#[test]
fn a_signer_that_fails_leaves_no_file_and_its_words_are_told_without_the_password() {
    if !cfg!(unix)
        || !with_password(
            "a_signer_that_fails_leaves_no_file_and_its_words_are_told_without_the_password",
        )
    {
        return;
    }
    let fixture = Fixture::new(&with_file());
    std::fs::write(fixture.tools.join("fail"), "").unwrap();
    let why = fixture.build("linux", true).unwrap_err();
    assert!(
        why.contains("cannot open it with ..") && why.contains("tried .."),
        "{why}"
    );
    assert!(!why.contains("hunter2"), "{why}");
    let file = fixture.noted("where.txt");
    assert!(!file.is_empty() && !Path::new(&file).exists(), "{file}");
}

#[test]
fn signtool_uses_the_certificate_store_and_never_takes_a_password() {
    if !cfg!(unix)
        || !with_password("signtool_uses_the_certificate_store_and_never_takes_a_password")
    {
        return;
    }
    let thumbprint = "0123456789".repeat(4);
    let fixture = Fixture::new(&format!("thumbprint={thumbprint}\n"));
    assert_eq!(fixture.needs("windows"), [""; 0]);
    assert_eq!(fixture.build("windows", true), Ok(Signing::Signed));
    assert_eq!(fixture.program(), "PROGRAM SIGNED");
    let calls = fixture.noted("calls.txt");
    assert!(calls.contains(&format!("/sha1 {thumbprint}")), "{calls}");
    assert!(fixture.needs("macos")[0].contains("Windows only"));

    let fixture = Fixture::new(&with_file());
    let needs = fixture.needs("windows");
    assert!(
        needs.len() == 1 && needs[0].contains("thumbprint"),
        "{needs:?}"
    );
    assert!(
        fixture
            .build("windows", true)
            .unwrap_err()
            .contains("thumbprint")
    );
    assert_eq!(fixture.noted("calls.txt"), "");
}

#[test]
fn what_is_missing_is_named_before_anything_is_built() {
    let fixture = Fixture::new("certificate=gone.pfx\n");
    assert!(fixture.needs("macos")[0].contains("gone.pfx"));
    let fixture = Fixture::new("certificate=app.pfx\npassword_env=LINTERNA_TEST_NEVER_SET\n");
    assert!(fixture.needs("macos")[0].contains("LINTERNA_TEST_NEVER_SET is not set"));
    assert!(
        fixture
            .build("macos", true)
            .unwrap_err()
            .contains("LINTERNA_TEST_NEVER_SET")
    );
    let properties = project_dir(&fixture.game).join("signing.properties");
    std::fs::remove_file(properties).unwrap();
    std::fs::remove_file(fixture.tools.join("osslsigncode")).unwrap();
    let needs = fixture.needs("linux");
    assert!(
        needs.len() == 2 && needs[0].contains("osslsigncode"),
        "{needs:?}"
    );
}

#[test]
fn an_unsigned_release_needs_and_runs_no_signer() {
    if !cfg!(unix) {
        return;
    }
    let fixture = Fixture::new("certificate=gone.pfx\n");
    conformance::check(&fixture.builder("windows"), &fixture.game).unwrap();
    assert_eq!(fixture.build("macos", false), Ok(Signing::Unsigned));
    assert_eq!(fixture.noted("calls.txt"), "");
    let folder = project_dir(&fixture.game);
    let ignored = std::fs::read_to_string(folder.join(".gitignore")).unwrap();
    assert_eq!(ignored, "signing.properties\n");
    let example = std::fs::read_to_string(folder.join("signing.properties.example")).unwrap();
    assert!(example.contains("\npassword_env=") && example.contains("# thumbprint="));
}
