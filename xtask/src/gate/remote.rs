//! Running the whole gate on Modal (F-48): the mode, the call, the returned result and the cross-platform proof.

/// Where a gate runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// On this machine; `forced` when `--local` overrode the config.
    Local { forced: bool },
    /// In a Modal container.
    Remote,
}

/// Whether `xtask/gate.toml` selects Modal. Only blank lines, `#` comments and one `ENGINE_GATE_REMOTE = "<v>"`
/// line with `<v>` either `modal` or `local` are accepted; anything else is an error (the file is protected, and a
/// typo must not silently pick a mode).
pub fn parse_config(text: &str) -> Result<bool, String> {
    let mut found = None;
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(format!("xtask/gate.toml: not `KEY = \"value\"`: {line}"));
        };
        if key.trim() != "ENGINE_GATE_REMOTE" || found.is_some() {
            return Err(format!("xtask/gate.toml: unknown or repeated key: {line}"));
        }
        found = Some(match value.trim() {
            "\"modal\"" => true,
            "\"local\"" => false,
            _ => {
                return Err(format!(
                    "xtask/gate.toml: value must be \"modal\" or \"local\": {line}"
                ));
            }
        });
    }
    Ok(found.unwrap_or(false))
}

/// The mode from `--remote`, `--local` and the config text (`None` when the file does not exist). A bad config is
/// an error even with `--local`.
pub fn mode(remote: bool, local: bool, config: Option<&str>) -> Result<Mode, String> {
    let configured = config.map(parse_config).transpose()?.unwrap_or(false);
    match (remote, local) {
        (true, true) => Err("--remote and --local cannot both be given".into()),
        (_, true) => Ok(Mode::Local { forced: true }),
        (true, _) => Ok(Mode::Remote),
        _ if configured => Ok(Mode::Remote),
        _ => Ok(Mode::Local { forced: false }),
    }
}

/// The mode as recorded in the report's `env` row.
pub fn mode_note(mode: Mode) -> String {
    match mode {
        Mode::Local { forced: true } => "mode: local (forced by --local)".into(),
        Mode::Local { forced: false } => "mode: local".into(),
        Mode::Remote => "mode: remote (Modal)".into(),
    }
}
