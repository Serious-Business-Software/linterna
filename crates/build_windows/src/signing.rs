//! What a game's owner says about signing Windows programs, in `windows/<Name>/signing.properties`. The file is
//! ignored by git, and even so it holds no password.

use anyhow::{Context, Result, bail, ensure};
use builders::GameInfo;
use std::fs;
use std::path::{Path, PathBuf};

/// The time server asked when `signing.properties` names none.
pub const DEFAULT_TIMESTAMP_URL: &str = "http://timestamp.digicert.com";
const IGNORE: &str = "signing.properties\n";
const EXAMPLE: &str = "\
# Copy to signing.properties (ignored by git) to sign Windows releases.
# On macOS and Linux: a .pfx file, and the environment variable that holds its password.
certificate=/path/to/code-signing.pfx
password_env=WINDOWS_SIGN_PASSWORD
# On Windows: the SHA-1 thumbprint of a certificate in your certificate store, instead of the two lines above.
# thumbprint=0123456789abcdef0123456789abcdef01234567
timestamp_url=http://timestamp.digicert.com
";

/// Where the certificate is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Certificate {
    /// A `.pfx` file.
    File(PathBuf),
    /// In the Windows certificate store, by its SHA-1 thumbprint.
    Store(String),
}

/// What `windows/<Name>/signing.properties` says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SigningConfig {
    pub certificate: Certificate,
    pub timestamp_url: String,
    /// The environment variable that holds the password of a `.pfx` file.
    pub password_env: Option<String>,
}

/// `windows/<Name>/` in the game's workspace.
pub fn project_dir(game: &GameInfo) -> PathBuf {
    game.root.join("windows").join(game.name())
}

/// Writes an example of the file, and has git ignore the real one.
pub fn prepare(game: &GameInfo) -> Result<()> {
    let dir = project_dir(game);
    fs::create_dir_all(&dir)?;
    for (name, text) in [
        (".gitignore", IGNORE),
        ("signing.properties.example", EXAMPLE),
    ] {
        if fs::read(dir.join(name)).ok().as_deref() != Some(text.as_bytes()) {
            fs::write(dir.join(name), text)?;
        }
    }
    Ok(())
}

/// Reads a `signing.properties`. A certificate's path is relative to the file.
pub fn parse_signing_properties(path: &Path) -> Result<SigningConfig> {
    let text = fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let (mut certificates, mut timestamp_url, mut password_env) = (Vec::new(), None, None);
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        // What is wrong is named by its key alone: the value could be a password.
        let (key, value) = line.split_once('=').context("a line is not key=value")?;
        let (key, value) = (key.trim(), value.trim());
        ensure!(!value.is_empty(), "{key} is empty");
        match key {
            "certificate" => {
                let file = path.parent().unwrap_or(Path::new("")).join(value);
                certificates.push(Certificate::File(file));
            }
            "thumbprint" => {
                let hex = value.replace(' ', "");
                let ok = hex.len() == 40 && hex.bytes().all(|b| b.is_ascii_hexdigit());
                ensure!(ok, "thumbprint must be 40 hexadecimal digits");
                certificates.push(Certificate::Store(hex));
            }
            "timestamp_url" => timestamp_url = Some(value.into()),
            "password_env" => {
                let ok = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
                ensure!(value.bytes().all(ok), "password_env must name a variable");
                password_env = Some(value.into());
            }
            "password" => bail!("a password must not be in this file: use password_env"),
            _ => bail!("unknown key {key:?}"),
        }
    }
    let certificate = certificates.pop().context("certificate is missing")?;
    ensure!(
        certificates.is_empty(),
        "give one certificate or thumbprint"
    );
    Ok(SigningConfig {
        certificate,
        timestamp_url: timestamp_url.unwrap_or_else(|| DEFAULT_TIMESTAMP_URL.into()),
        password_env,
    })
}
