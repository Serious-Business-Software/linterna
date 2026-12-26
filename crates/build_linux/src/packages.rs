//! Multi-format Linux release packaging (`tar.gz`, `deb`, `appimage`, `flatpak`) and metadata parsing.

use crate::archive::{TarEntry, write_tar_gz};
use crate::deb::{self, DebSpec, DesktopEntry};
use crate::tools;
use anyhow::{Context, Result, bail, ensure};
use builders::{Artifact, GameInfo, Need, Release, Signing};
use serde_json::json;
use std::path::{Component, Path};
use std::{collections::BTreeSet, fs, process::Command};

const FORMATS: [&str; 4] = ["tar.gz", "deb", "appimage", "flatpak"];
pub(crate) type Payload<'a> = (&'a [u8], &'a [u8], &'a [(String, Vec<u8>)]);

#[derive(Clone, Debug)]
pub(crate) struct PackageConfig(Vec<&'static str>, Option<Vec<u8>>, [String; 4], Option<u32>);

impl PackageConfig {
    pub(crate) fn parse(game: &GameInfo) -> Result<PackageConfig> {
        let get = |k, d: &str| -> Result<String> {
            match game.setting(k) {
                None => Ok(d.into()),
                Some(v) => Ok(v.as_str().with_context(|| format!("{k}: str"))?.into()),
            }
        };
        let formats = parse_formats(game)?;
        let icon = match game.setting("linux_icon") {
            None => None,
            Some(v) => {
                let rel = v.as_str().context("linux_icon must be a string")?;
                let p = Path::new(rel);
                let ok = |c| matches!(c, Component::Normal(_) | Component::CurDir);
                let safe = !p.is_absolute() && p.file_name().is_some() && p.components().all(ok);
                ensure!(safe, "linux_icon {rel:?} must be relative");
                let bytes =
                    fs::read(game.dir.join(p)).with_context(|| format!("linux_icon {rel}"))?;
                deb::validate_png(&bytes)?;
                Some(bytes)
            }
        };
        let def_id = format!("dev.seriousbusiness.{}", game.package);
        let def_desc = format!("{} game", game.display_name);
        let meta = [
            get("linux_app_id", &def_id)?,
            get("linux_categories", "Game;")?,
            get("linux_maintainer", "Linterna Game <noreply@example.com>")?,
            get("linux_description", &def_desc)?,
        ];
        deb::validate_app_id(&meta[0])?;
        deb::validate_categories(&meta[1])?;
        deb::single_line("linux_maintainer", &meta[2])?;
        deb::single_line("linux_description", &meta[3])?;
        let mut steam = None;
        if let Some(v) = game.setting("steam_app_id") {
            let id = v.as_u64().and_then(|n| u32::try_from(n).ok());
            steam = Some(id.filter(|&x| x > 0).context("steam_app_id must be > 0")?);
        }
        Ok(PackageConfig(formats, icon, meta, steam))
    }

    pub(crate) fn appimage_need(&self, tool: Option<&Path>) -> Option<Need> {
        let p = tool.unwrap_or(Path::new("appimagetool"));
        let miss = self.0.contains(&"appimage") && tools::resolve_program(p).is_none();
        let fix = "Install `appimagetool` from https://github.com/AppImage/appimagetool and add it to PATH.";
        miss.then(|| Need::new("appimagetool", fix))
    }

    pub(crate) fn emit(
        &self,
        game: &GameInfo,
        rel: &Release,
        (target, arch, glibc, stem): (&str, &str, &str, &str),
        (binary, version_json, videos): Payload<'_>,
        (tool, out): (Option<&Path>, &Path),
    ) -> Result<Vec<Artifact>> {
        let [app_id, categories, maintainer, description] = &self.2;
        let spec = DebSpec {
            package: &game.package,
            display_name: &game.display_name,
            version: &rel.version,
            build: rel.build,
            target,
            glibc,
            app_id,
            categories,
            maintainer,
            description,
            binary,
            version_json,
            videos,
            icon_png: self.1.as_deref(),
            steam_app_id: self.3,
        };
        let desk = deb::render_desktop_entry(&DesktopEntry {
            name: spec.display_name,
            exec: spec.package,
            icon: app_id,
            categories,
            comment: Some(description),
        })?;
        let tool = tool.unwrap_or(Path::new("appimagetool"));
        let mut arts = Vec::with_capacity(self.0.len());
        for &fmt in &self.0 {
            let (name, kind) = match fmt {
                "tar.gz" => (format!("{stem}.tar.gz"), "tar.gz"),
                "deb" => (format!("{stem}.deb"), "deb"),
                "appimage" => (format!("{stem}.AppImage"), "appimage"),
                _ => (format!("{stem}-flatpak.tar.gz"), "flatpak-bundle"),
            };
            let dest = out.join(&name);
            match fmt {
                "tar.gz" => write_tar_gz(&dest, &payload_files(&format!("{stem}/"), &spec))?,
                "deb" => deb::write_deb(&dest, &spec)?,
                "appimage" => appimage(&spec, &desk, (&game.root, arch, stem, tool), &dest)?,
                _ => flatpak(stem, &spec, &desk, &dest)?,
            }
            arts.push(Artifact::new(name, kind, Signing::NotNeeded));
        }
        Ok(arts)
    }
}

fn parse_formats(game: &GameInfo) -> Result<Vec<&'static str>> {
    let Some(val) = game.setting("linux_formats") else {
        return Ok(vec!["tar.gz"]);
    };
    let list = val.as_array().context("linux_formats must be an array")?;
    ensure!(!list.is_empty(), "linux_formats must not be empty");
    let (mut seen, mut out) = (BTreeSet::new(), Vec::with_capacity(list.len()));
    for item in list {
        let s = item.as_str().context("linux_formats must hold strings")?;
        let Some(&fmt) = FORMATS.iter().find(|&&x| x == s) else {
            bail!("unsupported linux_formats {s:?}");
        };
        ensure!(seen.insert(fmt), "duplicate linux_formats {s:?}");
        out.push(fmt);
    }
    Ok(out)
}

fn tar(path: String, bytes: Vec<u8>, mode: u32) -> TarEntry {
    TarEntry { path, bytes, mode }
}

fn payload_files(pre: &str, s: &DebSpec<'_>) -> Vec<TarEntry> {
    let mut out = vec![
        tar(format!("{pre}{}", s.package), s.binary.to_vec(), 0o755),
        tar(format!("{pre}version.json"), s.version_json.to_vec(), 0o644),
    ];
    for (r, b) in s.videos {
        out.push(tar(format!("{pre}videos/{r}"), b.clone(), 0o644));
    }
    if let Some(id) = s.steam_app_id {
        let txt = format!("{id}\n").into();
        out.push(tar(format!("{pre}steam_appid.txt"), txt, 0o644));
    }
    out
}

fn appimage(s: &DebSpec<'_>, d: &str, c: (&Path, &str, &str, &Path), dest: &Path) -> Result<()> {
    let (root, arch, stem, tool) = c;
    let resolved = tools::resolve_program(tool).context("appimagetool not found")?;
    let appdir = root.join(format!("target/linterna-appdir/{stem}.AppDir"));
    if appdir.exists() {
        fs::remove_dir_all(&appdir)?;
    }
    let put = |rel: &str, bytes: &[u8], exec: bool| -> Result<()> {
        let path = appdir.join(rel);
        if let Some(p) = path.parent() {
            fs::create_dir_all(p)?;
        }
        fs::write(&path, bytes).with_context(|| format!("writing {}", path.display()))?;
        #[cfg(unix)]
        if exec {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?;
        }
        let _ = exec;
        Ok(())
    };
    let sh = "#!/bin/sh\nHERE=\"$(dirname \"$(readlink -f \"$0\")\")\"";
    let run = format!("{sh}\nexec \"$HERE/usr/bin/{}\" \"$@\"\n", s.package);
    put("AppRun", run.as_bytes(), true)?;
    put(&format!("{}.desktop", s.app_id), d.as_bytes(), false)?;
    if let Some(icon) = s.icon_png {
        put(&format!("{}.png", s.app_id), icon, false)?;
    }
    for e in payload_files("usr/bin/", s) {
        put(&e.path, &e.bytes, e.mode == 0o755)?;
    }
    let mut cmd = Command::new(&resolved);
    let res = cmd.env("ARCH", arch).args([&appdir, dest]).output()?;
    let err = String::from_utf8_lossy(&res.stderr);
    ensure!(res.status.success(), "appimagetool ({}): {err}", res.status);
    ensure!(dest.is_file(), "missing output {}", dest.display());
    Ok(())
}

fn flatpak(stem: &str, s: &DebSpec<'_>, desk: &str, dest: &Path) -> Result<()> {
    let (pkg, id, root) = (s.package, s.app_id, format!("{stem}-flatpak"));
    let (e_id, e_name, e_desc) = (xml_esc(id), xml_esc(s.display_name), xml_esc(s.description));
    let (e_maint, e_ver) = (xml_esc(s.maintainer), xml_esc(s.version));
    let meta = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<component type=\"desktop-application\">\n\
           <id>{e_id}</id>\n  <name>{e_name}</name>\n  <summary>{e_desc}</summary>\n\
           <metadata_license>CC0-1.0</metadata_license>\n  <launchable type=\"desktop-id\">{e_id}.desktop</launchable>\n\
           <developer_name>{e_maint}</developer_name>\n  <releases>\n    <release version=\"{e_ver}\"/>\n  </releases>\n</component>\n"
    );
    let (mut cmds, mut srcs, mut entries) = (Vec::new(), Vec::new(), Vec::new());
    let mut add = |sub: &str, dir: &str, bytes: Vec<u8>, mode: u32| {
        let p = if mode == 0o755 { "755" } else { "644" };
        cmds.push(format!("install -Dm{p} {sub} {dir}/{sub}"));
        let mut src = json!({"type": "file", "path": sub});
        if let Some((d, _)) = sub.rsplit_once('/') {
            src["dest"] = json!(d);
        }
        srcs.push(src);
        entries.push(tar(format!("{root}/{sub}"), bytes, mode));
    };
    for e in payload_files("", s) {
        add(&e.path, "/app/bin", e.bytes, e.mode);
    }
    let (df, mf) = (format!("{id}.desktop"), format!("{id}.metainfo.xml"));
    add(
        &df,
        "/app/share/applications",
        desk.as_bytes().into(),
        0o644,
    );
    add(&mf, "/app/share/metainfo", meta.into_bytes(), 0o644);
    if let Some(icon) = s.icon_png {
        let (f, dir) = (format!("{id}.png"), "/app/share/icons/hicolor/256x256/apps");
        add(&f, dir, icon.to_vec(), 0o644);
    }
    let manifest = json!({
        "id": id, "runtime": "org.freedesktop.Platform", "runtime-version": "24.08",
        "sdk": "org.freedesktop.Sdk", "command": pkg,
        "finish-args": ["--socket=wayland", "--socket=fallback-x11", "--share=ipc", "--device=dri", "--socket=pulseaudio", "--device=input"],
        "modules": [{"name": pkg, "buildsystem": "simple", "build-commands": cmds, "sources": srcs}]
    });
    let js = format!("{}\n", serde_json::to_string_pretty(&manifest)?).into_bytes();
    entries.push(tar(format!("{root}/{id}.json"), js, 0o644));
    write_tar_gz(dest, &entries)
}

fn xml_esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
