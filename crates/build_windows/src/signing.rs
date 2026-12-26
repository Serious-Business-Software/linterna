//! Optional Authenticode signing (`signtool` / `osslsigncode`) and Unicode NSIS installer
//! generation for Windows releases.

use crate::archive::ZipEntry;
use crate::tools::has_program;
use crate::{Config, Windows};
use anyhow::{Context, Result, bail, ensure};
use builders::{GameInfo, Need};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Default RFC 3161 timestamp server when `timestamp_url` is omitted from `signing.properties`.
pub const DEFAULT_TIMESTAMP_URL: &str = "http://timestamp.digicert.com";
const GI: &str = "signing.properties\n";
const EX: &str = "# Copy to signing.properties (ignored by git) to sign Windows releases.\n\
certificate=/path/to/code-signing.pfx\ntimestamp_url=http://timestamp.digicert.com\n\
# password_env=WINDOWS_SIGN_PASSWORD\n";

/// Parsed settings from `windows/<Name>/signing.properties`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SigningConfig {
    pub certificate: PathBuf,
    pub timestamp_url: String,
    pub password_env: Option<String>,
}

/// Returns `windows/<Name>/` inside the game workspace.
pub fn project_dir(game: &GameInfo) -> PathBuf {
    game.root.join("windows").join(game.name())
}

pub(crate) fn prepare(game: &GameInfo) -> Result<()> {
    let dir = project_dir(game);
    fs::create_dir_all(&dir)?;
    for (n, b) in [(".gitignore", GI), ("signing.properties.example", EX)] {
        if fs::read(dir.join(n)).ok().as_deref() != Some(b.as_bytes()) {
            fs::write(dir.join(n), b)?;
        }
    }
    Ok(())
}

/// Parses `windows/<Name>/signing.properties`.
pub fn parse_signing_properties(path: &Path) -> Result<SigningConfig> {
    let text = fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let (mut cert, mut ts, mut pw) = (None, None, None);
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (k, v) = line.split_once('=').context("expected key=value")?;
        let (k, v) = (k.trim(), v.trim());
        ensure!(!v.is_empty(), "empty value for {k} in signing.properties");
        match k {
            "certificate" => cert = Some(PathBuf::from(v)),
            "timestamp_url" => ts = Some(v.into()),
            "password_env" => {
                ensure!(!v.contains(['=', ' ', '\t']), "invalid password_env {v:?}");
                pw = Some(v.into());
            }
            "password" => bail!("use password_env=<ENV_VAR>, never plaintext passwords"),
            other => bail!("unknown key {other:?} in signing.properties"),
        }
    }
    let c = cert.with_context(|| format!("{} missing `certificate`", path.display()))?;
    let t = ts.unwrap_or_else(|| DEFAULT_TIMESTAMP_URL.into());
    Ok(SigningConfig {
        certificate: c,
        timestamp_url: t,
        password_env: pw,
    })
}

pub(crate) fn needs(game: &GameInfo, win: &Windows, cfg: &Config, signed: bool) -> Vec<Need> {
    let (os, mut out) = (win.tools.host_os, Vec::new());
    if cfg.sign && signed {
        let (bin, fix) = match os {
            "windows" => ("signtool", "Install the Windows SDK (provides `signtool`)."),
            "macos" => ("osslsigncode", "Install with `brew install osslsigncode`."),
            _ => ("osslsigncode", "Install `osslsigncode`."),
        };
        if !has_program(win.signer.as_deref().unwrap_or(Path::new(bin))) {
            out.push(Need::new(format!("{bin} (Authenticode signer)"), fix));
        }
        let dir = project_dir(game);
        if parse_signing_properties(&dir.join("signing.properties")).is_err() {
            let cmd = game.setup_command("windows");
            let fix = format!("Add {}/signing.properties (or run `{cmd}`).", dir.display());
            out.push(Need::new("Windows Authenticode signing.properties", fix));
        }
    }
    let mk = win.makensis.as_deref().unwrap_or(Path::new("makensis"));
    if cfg.installer != "zip" && !has_program(mk) {
        let fix = match os {
            "macos" => "Install NSIS with `brew install nsis`.",
            "windows" => "Install NSIS (`winget install NSIS.NSIS`).",
            _ => "Install `nsis` via package manager.",
        };
        out.push(Need::new("makensis (NSIS Windows installer compiler)", fix));
    }
    out
}

pub(crate) fn sign_file(win: &Windows, cfg: &SigningConfig, src: &Path, dst: &Path) -> Result<()> {
    let pw = match &cfg.password_env {
        Some(v) => Some(std::env::var(v).with_context(|| format!("env {v:?} unset"))?),
        None => None,
    };
    if let Some(p) = dst.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(p)?;
    }
    let tmp = dst.with_extension("signing.tmp.exe");
    let _ = fs::remove_file(&tmp);
    let is_win = win.tools.host_os == "windows";
    let bin = ["osslsigncode", "signtool"][usize::from(is_win)];
    let mut cmd = Command::new(win.signer.as_deref().unwrap_or(Path::new(bin)));
    if is_win {
        fs::copy(src, &tmp)?;
        cmd.args(["sign", "/fd", "SHA256", "/td", "SHA256"])
            .args(["/tr", &cfg.timestamp_url]);
        cmd.args([Path::new("/f"), &cfg.certificate]);
    } else {
        cmd.args(["sign", "-pkcs12"]).arg(&cfg.certificate);
        cmd.args(["-h", "sha256", "-ts", &cfg.timestamp_url]);
    }
    if let Some(p) = &pw {
        cmd.args([["-pass", "/p"][usize::from(is_win)], p]);
    }
    if is_win {
        cmd.arg(&tmp);
    } else {
        cmd.args([Path::new("-in"), src, Path::new("-out"), &tmp]);
    }
    let out = cmd.output().with_context(|| format!("starting {bin}"))?;
    if !out.status.success() {
        let _ = fs::remove_file(&tmp);
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("{bin} failed: {}", err.trim());
    }
    ensure!(tmp.is_file(), "{bin} missing output");
    fs::rename(&tmp, dst).with_context(|| format!("moving {}", dst.display()))
}

pub(crate) fn build_nsis(
    ctx: (&GameInfo, &Windows, &Config, [&str; 2]),
    pack: (&[ZipEntry], Option<&SigningConfig>, &Path),
) -> Result<String> {
    let ((game, win, cfg, [ver, stem]), (entries, sign_cfg, out_dir)) = (ctx, pack);
    let setup = format!("{stem}-setup.exe");
    let dst = out_dir.join(&setup);
    let stage = game.root.join("target/linterna-windows-nsis").join(stem);
    let _ = fs::remove_dir_all(&stage);
    let (prefix, mut steam, mut vids) = (format!("{stem}/"), false, false);
    for e in entries {
        let rel = e.path.strip_prefix(&prefix).unwrap_or(&e.path);
        steam |= rel == "steam_appid.txt";
        vids |= rel.starts_with("videos/");
        let p = stage.join(rel);
        if let Some(dir) = p.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(&p, &e.bytes)?;
    }
    let esc = |s: &str| s.replace('$', "$$").replace('"', "$\\\"");
    let (disp, key) = (esc(&game.display_name), esc(&game.name()));
    let exe = esc(&format!("{}.exe", game.package));
    let co = cfg.company.as_str();
    let pub_n = esc([co, &game.display_name][usize::from(co.is_empty())]);
    let is_ico = |p: &Path| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("ico"));
    let ico = cfg.icon.as_deref().filter(|p| is_ico(p));
    let ico_ln = ico.map_or(String::new(), |p| {
        format!("Icon \"{}\"\n", esc(&p.to_string_lossy()))
    });
    let s_ln = ["", "  File \"${STAGE}/steam_appid.txt\"\n"][usize::from(steam)];
    let v_ln = ["", "  File /r \"${STAGE}/videos\"\n"][usize::from(vids)];
    let reg = format!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{key}");
    let (stg, out_s) = (esc(&stage.to_string_lossy()), esc(&dst.to_string_lossy()));
    let nsi = stage.with_file_name(format!("{stem}.nsi"));
    let body = format!(
        "Unicode True\n!define STAGE \"{stg}\"\nName \"{disp}\"\nOutFile \"{out_s}\"\nInstallDir \"$PROGRAMFILES64\\{disp}\"\nRequestExecutionLevel admin\n{ico_ln}\n\
         Section \"Install\"\n  SetOutPath \"$INSTDIR\"\n  File \"${{STAGE}}/{exe}\"\n  File \"${{STAGE}}/version.json\"\n{s_ln}{v_ln}  WriteUninstaller \"$INSTDIR\\Uninstall.exe\"\n\
           CreateDirectory \"$SMPROGRAMS\\{disp}\"\n  CreateShortCut \"$SMPROGRAMS\\{disp}\\{disp}.lnk\" \"$INSTDIR\\{exe}\"\n  CreateShortCut \"$SMPROGRAMS\\{disp}\\Uninstall.lnk\" \"$INSTDIR\\Uninstall.exe\"\n\
           CreateShortCut \"$DESKTOP\\{disp}.lnk\" \"$INSTDIR\\{exe}\"\n  WriteRegStr HKLM \"{reg}\" \"DisplayName\" \"{disp}\"\n  WriteRegStr HKLM \"{reg}\" \"DisplayVersion\" \"{}\"\n\
           WriteRegStr HKLM \"{reg}\" \"Publisher\" \"{pub_n}\"\n  WriteRegStr HKLM \"{reg}\" \"UninstallString\" '\"$INSTDIR\\Uninstall.exe\"'\nSectionEnd\n\n\
         Section \"Uninstall\"\n  Delete \"$DESKTOP\\{disp}.lnk\"\n  RMDir /r \"$SMPROGRAMS\\{disp}\"\n  RMDir /r \"$INSTDIR\"\n  DeleteRegKey HKLM \"{reg}\"\nSectionEnd\n",
        esc(ver),
    );
    fs::write(&nsi, body)?;
    let mut cmd = Command::new(win.makensis.as_deref().unwrap_or(Path::new("makensis")));
    cmd.current_dir(&game.root).arg(&nsi);
    let out = cmd.output().context("makensis")?;
    let err = String::from_utf8_lossy(&out.stderr);
    ensure!(out.status.success(), "makensis failed: {}", err.trim());
    ensure!(dst.is_file(), "makensis missing output");
    if let Some(sc) = sign_cfg {
        sign_file(win, sc, &dst, &dst)?;
    }
    Ok(setup)
}
