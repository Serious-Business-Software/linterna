//! Optional Authenticode signing, with `signtool` on Windows and `osslsigncode` elsewhere. A password is never on a
//! command line, where every program on the machine can read it, and never in what is printed.

use crate::Windows;
use crate::signing::{Certificate, SigningConfig, parse_signing_properties, project_dir};
use crate::tools::has_program;
use anyhow::{Context, Result, bail};
use builders::{GameInfo, Need};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

impl SigningConfig {
    /// The settings of `game`, if this machine's signer can use them.
    pub(crate) fn load(game: &GameInfo, win: &Windows) -> Result<SigningConfig> {
        let config = parse_signing_properties(&project_dir(game).join("signing.properties"))?;
        match (&config.certificate, win.tools.host_os == "windows") {
            (Certificate::Store(_), false) => {
                bail!("thumbprint works on Windows only: use certificate")
            }
            (Certificate::File(_), true) if config.password_env.is_some() => bail!(
                "signtool takes a password only on its command line, where other programs can read it: import the certificate into the Windows certificate store and use thumbprint"
            ),
            _ => {}
        }
        config.password()?;
        Ok(config)
    }

    fn password(&self) -> Result<Option<String>> {
        let Some(name) = &self.password_env else {
            return Ok(None);
        };
        let password = std::env::var(name).ok().filter(|p| !p.is_empty());
        let password = password.with_context(|| format!("the variable {name} is not set"))?;
        Ok(Some(password))
    }
}

pub(crate) fn needs(game: &GameInfo, win: &Windows) -> Vec<Need> {
    let mut needs = Vec::new();
    if !has_program(&win.signer()) {
        let fix = match win.tools.host_os {
            "windows" => "Install the Windows SDK, which has `signtool`, and add it to PATH.",
            "macos" => "Install it with `brew install osslsigncode`.",
            _ => "Install the package `osslsigncode`.",
        };
        needs.push(Need::new(
            format!("{} (signs programs)", win.signer_name()),
            fix,
        ));
    }
    let problem = match SigningConfig::load(game, win) {
        Ok(SigningConfig {
            certificate: Certificate::File(file),
            ..
        }) if !file.is_file() => {
            format!("there is no {}", file.display())
        }
        Ok(_) => return needs,
        Err(why) => format!("{why:#}"),
    };
    let (dir, command) = (project_dir(game), game.setup_command("windows"));
    let fix = format!(
        "Fill in {}/signing.properties (`{command}` writes an example).",
        dir.display()
    );
    needs.push(Need::new(format!("signing.properties: {problem}"), fix));
    needs
}

/// A file that only this user can read, holding a password for as long as this lives.
struct PasswordFile(PathBuf);

impl PasswordFile {
    fn new(password: &str) -> Result<PasswordFile> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("linterna-sign-{}-{number}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options
            .open(&path)
            .context("making a file for the password")?;
        let made = PasswordFile(path);
        std::io::Write::write_all(&mut file, password.as_bytes())?;
        Ok(made)
    }
}

impl Drop for PasswordFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// The signer, ready to sign. While it lives, the password may be in a private file.
pub(crate) struct Signer {
    program: PathBuf,
    /// Everything but the files.
    args: Vec<OsString>,
    in_place: bool,
    password: Option<(String, PasswordFile)>,
}

impl Signer {
    pub fn new(win: &Windows, config: &SigningConfig) -> Result<Signer> {
        let in_place = win.tools.host_os == "windows";
        let password = config.password()?;
        let password = password
            .map(|p| PasswordFile::new(&p).map(|file| (p, file)))
            .transpose()?;
        let mut args: Vec<OsString> = vec!["sign".into()];
        let mut add = |list: &[&str]| args.extend(list.iter().map(OsString::from));
        if in_place {
            add(&[
                "/fd",
                "SHA256",
                "/td",
                "SHA256",
                "/tr",
                &config.timestamp_url,
            ]);
        } else {
            add(&["-h", "sha256", "-ts", &config.timestamp_url]);
        }
        match &config.certificate {
            Certificate::Store(thumbprint) => add(&["/sha1", thumbprint]),
            Certificate::File(file) => {
                add(&[if in_place { "/f" } else { "-pkcs12" }]);
                args.push(file.into());
            }
        }
        if let Some((_, file)) = &password {
            args.extend(["-readpass".into(), file.0.clone().into()]);
        }
        let program = win.signer();
        Ok(Signer {
            program,
            args,
            in_place,
            password,
        })
    }

    /// Signs `from` into `to`, which may be the same file.
    pub fn sign(&self, from: &Path, to: &Path) -> Result<()> {
        let part = to.with_extension("signing.exe");
        let _ = fs::remove_file(&part);
        let mut command = Command::new(&self.program);
        command.args(&self.args).stdin(Stdio::null());
        if self.in_place {
            fs::copy(from, &part)?;
            command.arg(&part);
        } else {
            command.arg("-in").arg(from).arg("-out").arg(&part);
        }
        let name = self.program.display();
        let done = command
            .output()
            .with_context(|| format!("starting {name}"))?;
        if !done.status.success() || !part.is_file() {
            let _ = fs::remove_file(&part);
            bail!(
                "{name} did not sign ({}): {}",
                done.status,
                self.said(&done)
            );
        }
        fs::rename(&part, to).with_context(|| format!("writing {}", to.display()))
    }

    /// Writes a script to `dir` that signs the file it is given, and returns the command that runs it from there. The
    /// script says where the password file is, not what is in it.
    pub fn write_script(&self, dir: &Path) -> Result<&'static str> {
        let words = std::iter::once(self.program.as_os_str()).chain(self.args.iter().map(|a| &**a));
        let words = words.map(|w| w.to_string_lossy());
        let (name, command, script) = if self.in_place {
            let words: Vec<_> = words
                .map(|w| format!("\"{}\"", w.replace('%', "%%")))
                .collect();
            let script = format!("@{} \"%~1\"\r\n", words.join(" "));
            ("sign.cmd", "sign.cmd", script)
        } else {
            let words: Vec<_> = words
                .map(|w| format!("'{}'", w.replace('\'', r"'\''")))
                .collect();
            let sign = format!("{} -in \"$1\" -out \"$1.signed\"", words.join(" "));
            let script = format!("set -eu\n{sign} </dev/null\nmv -f \"$1.signed\" \"$1\"\n");
            ("sign.sh", "sh sign.sh", script)
        };
        fs::write(dir.join(name), script)?;
        Ok(command)
    }

    /// What a program printed, without the password.
    pub fn said(&self, output: &std::process::Output) -> String {
        let text = [&output.stdout[..], &output.stderr[..]].concat();
        let text = String::from_utf8_lossy(&text).trim().to_owned();
        match &self.password {
            Some((password, _)) => text.replace(password.as_str(), ".."),
            None => text,
        }
    }
}
