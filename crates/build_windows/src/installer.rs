//! An installer for a Windows release, written as an NSIS script and made by `makensis`.

use crate::archive::ZipEntry;
use crate::signer::Signer;
use crate::{Config, Windows, tools};
use anyhow::{Context, Result, ensure};
use builders::{GameInfo, Need};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::{fs, process::Command};

fn makensis(win: &Windows) -> PathBuf {
    let program = win.makensis.clone();
    program.unwrap_or_else(|| "makensis".into())
}

pub(crate) fn need(win: &Windows) -> Option<Need> {
    let fix = match win.tools.host_os {
        "macos" => "Install NSIS 3.08 or later with `brew install makensis`.",
        "windows" => "Install NSIS 3.08 or later and add it to PATH.",
        _ => "Install NSIS 3.08 or later (the package `nsis`).",
    };
    let missing = !tools::has_program(&makensis(win));
    missing.then(|| Need::new("makensis (makes the Windows installer)", fix))
}

/// Text inside the double quotes of an NSIS script.
fn text(s: &str) -> String {
    let s = s.replace(|c: char| c.is_control(), " ");
    s.replace('$', "$$").replace('"', "$\\\"")
}

/// What Windows allows of a name in the name of a folder.
fn folder(name: &str) -> String {
    let allowed = |c: &char| !c.is_control() && !"<>:\"/\\|?*".contains(*c);
    let name: String = name.chars().filter(allowed).collect();
    name.trim_end_matches(['.', ' ']).trim_start().to_owned()
}

/// Makes `dest` from the files of the release's archive, all of them under `stem`. With a signer, both the installer
/// and the uninstaller inside it are signed.
pub(crate) fn build(
    (win, game, config): (&Windows, &GameInfo, &Config),
    (version, stem): (&str, &str),
    entries: &[ZipEntry],
    signer: Option<&Signer>,
    dest: &Path,
) -> Result<()> {
    let work = game.root.join("target/linterna-windows-nsis").join(stem);
    let _ = fs::remove_dir_all(&work);
    for entry in entries {
        let name = entry.path.strip_prefix(stem).unwrap_or(&entry.path);
        let path = work.join("files").join(name.trim_start_matches('/'));
        fs::create_dir_all(path.parent().unwrap_or(&work))?;
        fs::write(&path, &entry.bytes)?;
    }
    let slash = ["/", "\\"][usize::from(win.tools.host_os == "windows")];
    let videos = work.join("files/videos").is_dir();
    let (name, exe) = (text(&game.display_name), text(&game.package));
    let dir = match folder(&game.display_name) {
        dir if dir.is_empty() => game.name(),
        dir => text(&dir),
    };
    let company = match config.company.as_str() {
        "" => &name,
        company => &text(company),
    };
    let key = format!(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{}",
        game.name()
    );
    // The mark at the start tells `makensis` that this is UTF-8.
    let mut nsi = format!("\u{feff}Unicode True\nName \"{name}\"\n");
    let ico = |p: &&PathBuf| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("ico"));
    if let Some(icon) = config.icon.as_ref().filter(ico) {
        let icon = text(&icon.to_string_lossy());
        writeln!(nsi, "Icon \"{icon}\"\nUninstallIcon \"{icon}\"")?;
    }
    if let Some(signer) = signer {
        // Without `= 0` a signer that fails would not stop `makensis`.
        let sign = signer.write_script(&work)?;
        writeln!(nsi, "!uninstfinalize '{sign} \"%1\"' = 0")?;
    }
    let (add_videos, drop_videos) = match videos {
        true => (
            format!("  File /r \"files{slash}videos\"\n"),
            "  RMDir /r \"$INSTDIR\\videos\"\n",
        ),
        false => Default::default(),
    };
    write!(
        nsi,
        r#"OutFile "{out}"
InstallDir "$PROGRAMFILES64\{dir}"
RequestExecutionLevel admin

Section "Install"
  SetOutPath "$INSTDIR"
  File "files{slash}{exe}.exe"
  File "files{slash}version.json"
{add_videos}  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateDirectory "$SMPROGRAMS\{dir}"
  CreateShortCut "$SMPROGRAMS\{dir}\{dir}.lnk" "$INSTDIR\{exe}.exe"
  CreateShortCut "$SMPROGRAMS\{dir}\Uninstall.lnk" "$INSTDIR\Uninstall.exe"
  CreateShortCut "$DESKTOP\{dir}.lnk" "$INSTDIR\{exe}.exe"
  WriteRegStr HKLM "{key}" "DisplayName" "{name}"
  WriteRegStr HKLM "{key}" "DisplayVersion" "{version}"
  WriteRegStr HKLM "{key}" "Publisher" "{company}"
  WriteRegStr HKLM "{key}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
SectionEnd

; Only what was installed is deleted: the player may have picked a folder that holds other things.
Section "Uninstall"
  Delete "$INSTDIR\{exe}.exe"
  Delete "$INSTDIR\version.json"
{drop_videos}  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$DESKTOP\{dir}.lnk"
  RMDir /r "$SMPROGRAMS\{dir}"
  DeleteRegKey HKLM "{key}"
SectionEnd
"#,
        out = text(&std::path::absolute(dest)?.to_string_lossy()),
        version = text(version),
    )?;
    fs::write(work.join("installer.nsi"), nsi)?;
    let mut command = Command::new(makensis(win));
    command.current_dir(&work).arg("installer.nsi");
    let done = command.output().context("starting makensis")?;
    // It writes its errors to either.
    let said = match signer {
        Some(signer) => signer.said(&done),
        None => String::from_utf8_lossy(&[&done.stdout[..], &done.stderr].concat()).into_owned(),
    };
    let ok = done.status.success() && dest.is_file();
    ensure!(
        ok,
        "makensis did not make the installer ({}): {said}",
        done.status
    );
    signer.map_or(Ok(()), |signer| signer.sign(dest, dest))
}
