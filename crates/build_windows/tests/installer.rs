//! The Windows installer: what it installs and removes, and that all of it is signed.

use build_windows::signing::project_dir;
use build_windows::{Tools, Windows};
use builders::{Artifact, Builder, GameInfo, Signing, conformance};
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
cat "$pass" > "$here/password.txt"
printf '%s' "$pass" > "$here/where.txt"
case "$in" in *uninstaller*) if [ -e "$here/fail" ]; then cat "$pass"; exit 1; fi ;; esac
{ cat "$in"; printf ' SIGNED'; } > "$out"
"#;

/// As the real one does, it runs in the script's folder, wants every file the script names, hands the uninstaller to
/// the script's command, stops if that fails, and prints what it runs.
const MAKENSIS: &str = r#"#!/bin/sh
set -eu
here=$(dirname "$0")
cp "$1" "$here/installer.nsi"
sed -n 's/^  File "\(.*\)"$/\1/p; s/^  File \/r "\(.*\)"$/\1/p' "$1" | while read -r file; do test -e "$file"; done
printf 'UNINSTALLER' > "uninstaller 1.tmp"
sign=$(sed -n "s/^!uninstfinalize '\(.*\)' = 0$/\1/p" "$1")
if [ -n "$sign" ]; then
    command=$(printf '%s' "$sign" | sed 's/%1/uninstaller 1.tmp/')
    echo "UninstFinalize command: $command"
    sh -c "$command" || { echo "UninstFinalize command returned $?, aborting"; exit 1; }
fi
out=$(sed -n 's/^OutFile "\(.*\)"$/\1/p' "$1")
{ printf 'INSTALLER('; cat "uninstaller 1.tmp"; printf ')'; } > "$out"
"#;

struct Fixture {
    game: GameInfo,
    tools: PathBuf,
}

impl Fixture {
    fn new(settings: &str) -> Fixture {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("build windows installer-{}-{number}", std::process::id());
        let root = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&root);
        let game = conformance::sample_game(&root).unwrap();
        let manifest = game.dir.join("Cargo.toml");
        let text = std::fs::read_to_string(&manifest).unwrap();
        let text = format!("{text}\n[package.metadata.linterna]\n{settings}");
        std::fs::write(&manifest, text).unwrap();
        let game = GameInfo::load(&root, "coin_rush").unwrap();
        let tools = root.join("target/tools");
        std::fs::create_dir_all(&tools).unwrap();
        let programs = [
            ("cargo", CARGO),
            ("osslsigncode", OSSLSIGNCODE),
            ("makensis", MAKENSIS),
        ];
        for (name, body) in programs {
            std::fs::write(tools.join(name), body).unwrap();
            let done = Command::new("chmod")
                .arg("+x")
                .arg(tools.join(name))
                .status();
            assert!(done.unwrap().success());
        }
        std::fs::create_dir_all(project_dir(&game)).unwrap();
        let properties = format!("certificate=app.pfx\npassword_env={VARIABLE}\n");
        std::fs::write(project_dir(&game).join("signing.properties"), properties).unwrap();
        Fixture { game, tools }
    }

    fn builder(&self) -> Windows {
        Windows::with_tools(Tools {
            host_os: "macos",
            cargo: self.tools.join("cargo"),
            cargo_xwin: "cargo-xwin".into(),
            llvm_bin: None,
            target_installed: Some(|_, _| true),
        })
        .with_signer(self.tools.join("osslsigncode"))
        .with_makensis(self.tools.join("makensis"))
    }

    fn build(&self, signed: bool) -> Result<Vec<Artifact>, String> {
        std::fs::create_dir_all(self.out()).unwrap();
        let release = self.game.release(signed).unwrap();
        let built = self.builder().build(&self.game, &release, &self.out());
        built.map_err(|e| format!("{e:#}"))
    }

    fn out(&self) -> PathBuf {
        self.game.root.join("out")
    }

    fn noted(&self, file: &str) -> String {
        std::fs::read_to_string(self.tools.join(file)).unwrap()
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

/// Every file under `folder` that holds `word`.
fn holding(folder: &Path, word: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(holding(&path, word));
        } else if String::from_utf8_lossy(&std::fs::read(&path).unwrap()).contains(word) {
            found.push(path);
        }
    }
    found
}

#[test]
fn the_program_the_uninstaller_and_the_installer_are_all_signed() {
    if !cfg!(unix) || !with_password("the_program_the_uninstaller_and_the_installer_are_all_signed")
    {
        return;
    }
    let fixture = Fixture::new("windows_sign = true\nwindows_installer = \"both\"\n");
    let built = fixture.build(true).unwrap();
    let kinds: Vec<_> = built.iter().map(|a| (a.kind.as_str(), a.signing)).collect();
    assert_eq!(kinds, [("zip", Signing::Signed), ("exe", Signing::Signed)]);
    assert_eq!(
        built[1].path,
        PathBuf::from("CoinRush-1.0.0-1-windows-x86_64-setup.exe")
    );
    let installer = std::fs::read_to_string(fixture.out().join(&built[1].path)).unwrap();
    assert_eq!(installer, "INSTALLER(UNINSTALLER SIGNED) SIGNED");
    let work = fixture.game.root.join("target/linterna-windows-nsis");
    let program = holding(&work, "PROGRAM SIGNED");
    assert_eq!(program.len(), 1, "{program:?}");

    assert_eq!(fixture.noted("password.txt"), PASSWORD);
    std::fs::remove_file(fixture.tools.join("password.txt")).unwrap();
    let leaks = holding(&fixture.game.root, "hunter2");
    assert!(leaks.is_empty(), "{leaks:?}");
    assert!(!Path::new(&fixture.noted("where.txt")).exists());
}

#[test]
fn an_uninstaller_that_cannot_be_signed_stops_the_release() {
    if !cfg!(unix) || !with_password("an_uninstaller_that_cannot_be_signed_stops_the_release") {
        return;
    }
    let fixture = Fixture::new("windows_sign = true\nwindows_installer = \"nsis\"\n");
    std::fs::write(fixture.tools.join("fail"), "").unwrap();
    let why = fixture.build(true).unwrap_err();
    assert!(why.contains("UninstFinalize command returned 1"), "{why}");
    assert!(!why.contains("hunter2"), "{why}");
    assert!(!Path::new(&fixture.noted("where.txt")).exists());
}

#[test]
fn it_removes_only_what_it_installed() {
    if !cfg!(unix) {
        return;
    }
    let fixture =
        Fixture::new("windows_installer = \"nsis\"\nwindows_company = \"Coin \\\"$Co\"\n");
    let folder = fixture.game.dir.join("videos");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("intro.ogv"), "VIDEO").unwrap();
    let assets = r#"{"images":{},"videos":{"intro":{"path":"intro.ogv","license":"CC0-1.0","attribution":"x"}}}"#;
    std::fs::write(fixture.game.dir.join("assets.json"), assets).unwrap();
    let built = fixture.build(false).unwrap();
    assert_eq!((built.len(), built[0].signing), (1, Signing::NotNeeded));
    let script = fixture.noted("installer.nsi");
    assert!(script.starts_with("\u{feff}Unicode True\n"), "{script}");
    assert!(!script.contains("uninstfinalize") && !script.contains("steam_appid"));
    assert!(script.contains(r#""Publisher" "Coin $\"$$Co""#), "{script}");
    let (install, uninstall) = script.split_once("Section \"Uninstall\"").unwrap();
    for file in ["coin_rush.exe", "version.json"] {
        assert!(
            install.contains(&format!("  File \"files/{file}\"\n")),
            "{script}"
        );
        assert!(
            uninstall.contains(&format!("  Delete \"$INSTDIR\\{file}\"\n")),
            "{script}"
        );
    }
    assert!(install.contains("  File /r \"files/videos\"\n"), "{script}");
    assert!(
        uninstall.contains("  RMDir /r \"$INSTDIR\\videos\"\n"),
        "{script}"
    );
    assert!(uninstall.contains("  RMDir \"$INSTDIR\"\n"), "{script}");
    assert!(!uninstall.contains("/r \"$INSTDIR\"\n"), "{script}");
}

#[test]
fn a_name_that_windows_does_not_allow_for_a_folder_is_made_one() {
    if !cfg!(unix) {
        return;
    }
    let mut fixture = Fixture::new("windows_installer = \"nsis\"\n");
    fixture.game.display_name = "Coin: \"Rush\" für $5?".into();
    fixture.build(false).unwrap();
    let script = fixture.noted("installer.nsi");
    assert!(
        script.contains("\nName \"Coin: $\\\"Rush$\\\" für $$5?\"\n"),
        "{script}"
    );
    assert!(
        script.contains("\nInstallDir \"$PROGRAMFILES64\\Coin Rush für $$5\"\n"),
        "{script}"
    );
}

#[test]
fn makensis_is_needed_only_for_an_installer() {
    for (settings, needed) in [
        ("", false),
        ("windows_installer = \"zip\"\n", false),
        ("windows_installer = \"both\"\n", true),
    ] {
        let fixture = Fixture::new(settings);
        let builder = fixture.builder().with_makensis("/nowhere/makensis");
        let needs = builder.needs(&fixture.game, &fixture.game.release(false).unwrap());
        assert_eq!(
            needs.iter().any(|n| n.what.contains("makensis")),
            needed,
            "{settings}"
        );
    }
    let fixture = Fixture::new("windows_installer = \"msi\"\n");
    let release = fixture.game.release(false).unwrap();
    let why = fixture
        .builder()
        .prepare(&fixture.game, &release)
        .unwrap_err();
    assert!(why.to_string().contains("windows_installer"), "{why}");
}
