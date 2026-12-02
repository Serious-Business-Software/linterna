//! Running the whole gate on Modal (F-48): the mode, the call, the returned result and the cross-platform proof.

use super::report::{Report, Status};
use fixed::StateHash;
use serde_json::Value;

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

/// What a Modal run returned: the container gate's rows and timings, the Linux hashes of the cross-platform
/// scenario (or why there are none) and a one-line note on where it ran.
#[derive(Debug)]
pub struct RemoteRun {
    pub rows: Vec<(String, Status, String)>,
    pub timings: Vec<(String, f64)>,
    pub xp: Result<Vec<String>, String>,
    pub info: String,
}

fn status_of(text: &str) -> Option<Status> {
    match text {
        "PASS" => Some(Status::Pass),
        "FAIL" => Some(Status::Fail),
        "SKIP" => Some(Status::Skip),
        _ => None,
    }
}

/// Parses the remote result JSON. A `{"error": ..}` result, a missing or mistyped field, an unknown status, no rows
/// or a malformed hash is an error; the gate then fails closed.
pub fn parse_result(text: &str) -> Result<RemoteRun, String> {
    let malformed = |what: &str| format!("malformed remote result: {what}");
    let v: Value = serde_json::from_str(text).map_err(|e| malformed(&e.to_string()))?;
    if let Some(e) = v.get("error") {
        return Err(format!(
            "remote gate failed: {}",
            e.as_str().unwrap_or("unknown error")
        ));
    }
    let list = |key: &str| {
        v.get(key)
            .and_then(Value::as_array)
            .ok_or_else(|| malformed(key))
    };
    let mut rows = Vec::new();
    for r in list("rows")? {
        let cell = |i: usize| r.get(i).and_then(Value::as_str);
        match (
            cell(0),
            cell(1).and_then(status_of),
            cell(2),
            r.as_array().map(Vec::len),
        ) {
            (Some(c), Some(s), Some(d), Some(3)) if !c.is_empty() => {
                rows.push((c.into(), s, d.into()))
            }
            _ => return Err(malformed(&format!("row {r}"))),
        }
    }
    let mut timings = Vec::new();
    for t in list("timings")? {
        match (
            t.get(0).and_then(Value::as_str),
            t.get(1).and_then(Value::as_f64),
        ) {
            (Some(name), Some(secs)) => timings.push((name.to_string(), secs)),
            _ => return Err(malformed(&format!("timing {t}"))),
        }
    }
    let xp = match (
        v["xp"].get("hashes").and_then(Value::as_array),
        v["xp"]["error"].as_str(),
    ) {
        (Some(h), None) => {
            let h: Option<Vec<String>> = h.iter().map(|x| x.as_str().map(String::from)).collect();
            match h {
                Some(h) if h.iter().all(|x| StateHash::from_hex(x).is_some()) => Ok(h),
                _ => return Err(malformed("xp hashes")),
            }
        }
        (None, Some(e)) => Err(e.to_string()),
        _ => return Err(malformed("xp")),
    };
    let info = v
        .get("info")
        .and_then(Value::as_str)
        .ok_or_else(|| malformed("info"))?;
    if rows.is_empty() {
        return Err(malformed("no rows"));
    }
    Ok(RemoteRun {
        rows,
        timings,
        xp,
        info: info.into(),
    })
}

/// Linux (`remote`) against macOS (`local`) hashes of one scenario, bit for bit.
pub fn cross_platform(remote: &[String], local: &[String]) -> Result<(), String> {
    let parse = |h: &[String]| {
        h.iter()
            .map(|x| StateHash::from_hex(x))
            .collect::<Option<Vec<_>>>()
    };
    let (Some(a), Some(b)) = (parse(remote), parse(local)) else {
        return Err("cross-platform: malformed hash".into());
    };
    if a.is_empty() || b.is_empty() {
        return Err("cross-platform: no hashes to compare".into());
    }
    match replay::first_divergence(&a, &b) {
        None => Ok(()),
        Some(t) => Err(format!("cross-platform divergence at tick {t}")),
    }
}

const IDENTITY: [&str; 3] = ["env", "parent", "clean"];

/// Adds the remote result to `report`, which holds the local `env`, `parent` and `clean` rows. `checks` is the
/// registry (id, active). Identity rows merge (either side failing fails it); every other row is the container's,
/// in its order, with `determinism` also requiring the Linux and macOS hashes to match. A remote error, or a result
/// missing an active check, fails every active check with the reason, keeping the local report's shape.
pub fn merge(
    report: &mut Report,
    remote: Result<RemoteRun, String>,
    local_xp: Result<Vec<String>, String>,
    checks: &[(String, bool)],
) {
    let remote = remote.and_then(|run| {
        let missing = checks
            .iter()
            .find(|(id, on)| *on && !run.rows.iter().any(|r| &r.0 == id));
        match missing {
            Some((id, _)) => Err(format!("malformed remote result: no {id} row")),
            None => Ok(run),
        }
    });
    let run = match remote {
        Ok(run) => run,
        Err(e) => {
            for (id, on) in checks.iter().filter(|c| !IDENTITY.contains(&c.0.as_str())) {
                let (status, detail) = match on {
                    true => (Status::Fail, format!("remote: {e}")),
                    false => (Status::Skip, "SKIP (inactive)".into()),
                };
                report.rows.push((id.clone(), status, detail));
            }
            return;
        }
    };
    for (check, status, detail) in run.rows {
        if let Some(local) = report
            .rows
            .iter_mut()
            .find(|r| r.0 == check && IDENTITY.contains(&check.as_str()))
        {
            if status == Status::Fail {
                local.1 = Status::Fail;
            }
            local.2 = format!("{}; remote: {detail}", local.2);
            continue;
        }
        let (status, detail) = match check.as_str() {
            "determinism" => with_cross_platform(status, detail, &run.xp, &local_xp),
            _ => (status, detail),
        };
        report.rows.push((check, status, detail));
    }
    if let Some(env) = report.rows.iter_mut().find(|r| r.0 == "env") {
        env.2 = format!("{}; remote: {}", env.2, run.info);
    }
    let lock = |n: &str| n.starts_with("lock wait");
    report
        .timings
        .extend(run.timings.into_iter().filter(|t| !lock(&t.0)));
}

fn with_cross_platform(
    status: Status,
    detail: String,
    remote: &Result<Vec<String>, String>,
    local: &Result<Vec<String>, String>,
) -> (Status, String) {
    let compared = match (remote, local) {
        (Ok(r), Ok(l)) => cross_platform(r, l).map(|()| r.len()),
        (Err(e), _) => Err(format!("cross-platform check failed on Linux: {e}")),
        (_, Err(e)) => Err(format!("cross-platform check failed on macOS: {e}")),
    };
    match compared {
        Ok(n) => (
            status,
            format!("{detail}; cross-platform: {n} hashes bit-identical on Linux and macOS"),
        ),
        Err(e) => (Status::Fail, format!("{e}\n{detail}")),
    }
}
