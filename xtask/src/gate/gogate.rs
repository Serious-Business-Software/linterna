//! Submitting remote gates to Hetzner via `gogate` (no Modal).

use super::GateArgs;
use super::remote::{self, GATE_EPOCH, TRUSTED_REF, TRUSTED_URL, forwarded, spawn_retrying_busy};
use super::report::{Report, Status};
use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

const IDENTITY: [&str; 3] = ["env", "parent", "clean"];

#[derive(Debug, Default)]
pub struct ParsedLog {
    pub rows: Vec<(String, Status, String)>,
    pub timings: Vec<(String, f64)>,
}

fn push_to_mirror(repo: &Path, j: &str, p: &str, c: &str) -> Result<(), String> {
    let git = |args: &[&str]| -> Result<String, String> {
        let mut cmd = Command::new("git");
        for (k, _) in std::env::vars_os() {
            if k.to_string_lossy().starts_with("GIT_") {
                cmd.env_remove(k);
            }
        }
        let o = cmd.current_dir(repo).args(args).output();
        let o = o.map_err(|e| format!("git: {e}"))?;
        if !o.status.success() {
            let e = String::from_utf8_lossy(&o.stderr);
            return Err(format!("git {} failed: {}", args.join(" "), e.trim()));
        }
        Ok(String::from_utf8_lossy(&o.stdout).into_owned())
    };
    let raw = git(&["config", "--get", "gogate.remote"]).unwrap_or_default();
    let remote = if raw.trim().is_empty() {
        "hz"
    } else {
        raw.trim()
    };
    let valid = |b: u8| b.is_ascii_alphanumeric() || b"._/-".contains(&b);
    if remote.starts_with('-') || !remote.bytes().all(valid) {
        return Err(format!("invalid gogate remote name {remote:?}"));
    }
    git(&["remote", "get-url", "--", remote])
        .map_err(|_| format!("git remote `{remote}` is not configured"))?;
    let mut specs = vec![
        format!("{j}:refs/heads/gate/judge-{}", &j[..12.min(j.len())]),
        format!("{p}:refs/heads/gate/{}", &p[..12.min(p.len())]),
        format!("{c}:refs/heads/gate/{}", &c[..12.min(c.len())]),
    ];
    specs.dedup();
    let mut args = vec!["push", "-q", "--", remote];
    args.extend(specs.iter().map(String::as_str));
    git(&args).map(drop)
}

fn find_cli(path: Option<&OsString>) -> Result<PathBuf, String> {
    let env = std::env::var_os("PATH").unwrap_or_default();
    let mut dirs: Vec<PathBuf> = std::env::split_paths(path.unwrap_or(&env)).collect();
    if path.is_none()
        && let Some(h) = std::env::var_os("HOME")
    {
        dirs.push(PathBuf::from(h).join(".local/bin"));
    }
    let ok = |p: &Path| {
        std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    };
    let pick = |d: PathBuf| ["gogate", "gate"].iter().map(|b| d.join(b)).find(|p| ok(p));
    dirs.into_iter()
        .find_map(pick)
        .ok_or_else(|| "gogate CLI (`gogate` or `gate`) not found on PATH".into())
}

fn job_id_of(so: &str, se: &str) -> Option<String> {
    let ok = |w: &&str| {
        w.strip_prefix("g-")
            .is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit()))
    };
    let a = so.lines().rev().filter_map(|l| l.split_whitespace().next());
    let b = se
        .lines()
        .filter_map(|l| l.strip_prefix("gate: ")?.split_whitespace().next());
    a.chain(b).find(ok).map(String::from)
}

/// Parses `[PASS]`/`[FAIL]`/`[SKIP]` rows (deduplicating repeats) and `[time]` rows from a gogate log.
pub fn parse_log(text: &str) -> ParsedLog {
    let (mut out, mut in_fail) = (ParsedLog::default(), false);
    for line in text.lines() {
        let st = match line.get(..7) {
            Some("[PASS] ") => Some(Status::Pass),
            Some("[FAIL] ") => Some(Status::Fail),
            Some("[SKIP] ") => Some(Status::Skip),
            _ => None,
        };
        if let Some(st) = st
            && let Some((c, d)) = line[7..].split_once(": ")
            && !c.is_empty()
            && !c.contains(char::is_whitespace)
        {
            in_fail = st == Status::Fail;
            out.rows.retain(|r| r.0 != c);
            out.rows.push((c.into(), st, d.into()));
        } else if let Some(rest) = line.strip_prefix("[time] ") {
            in_fail = false;
            if let Some((s, w)) = rest.split_once(" s ")
                && let Ok(secs) = s.trim().parse::<f64>()
                && !w.contains(" (in ")
                && w != "total"
                && !w.starts_with("lock wait")
            {
                out.timings.push((w.into(), secs));
            }
        } else if ["[gogate ", "report: ", "GATE: "]
            .iter()
            .any(|p| line.starts_with(p))
        {
            in_fail = false;
        } else if in_fail && let Some(last) = out.rows.last_mut() {
            last.2.push('\n');
            last.2.push_str(line);
        }
    }
    out
}

/// Pushes judge, parent, and candidate to the Hetzner mirror and submits via `gogate`.
pub fn ship(r: &mut Report, repo: &Path, a: &GateArgs, revs: (&str, &str), ch: &[(String, bool)]) {
    let trust = remote::trusted_tip(repo).map(|tip| (tip, GATE_EPOCH.to_string()));
    ship_with(r, repo, a, revs, ch, trust, None);
}

#[allow(clippy::too_many_arguments)]
pub fn ship_with(
    report: &mut Report,
    repo: &Path,
    args: &GateArgs,
    (parent, candidate): (&str, &str),
    checks: &[(String, bool)],
    trust: Result<(String, String), String>,
    path: Option<OsString>,
) {
    let judged = trust.and_then(|(t, e)| Ok((remote::judge(repo, parent, candidate, &t, &e)?, t)));
    let mut note = String::new();
    let res = judged.as_ref().map_err(Clone::clone).and_then(|(j, _)| {
        let cli = find_cli(path.as_ref())?;
        push_to_mirror(repo, j, parent, candidate)?;
        let label = &candidate[..12.min(candidate.len())];
        let repo_s = repo.to_string_lossy().into_owned();
        let mut fwd = forwarded(args);
        if let Some(s) = args.parent_run_limit {
            fwd.extend(["--parent-run-limit".into(), s.to_string()]);
        }
        let mk = || {
            let mut cmd = Command::new(&cli);
            if let Some(v) = &path {
                cmd.env("PATH", v);
            }
            cmd.stdin(Stdio::null());
            cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
            cmd
        };
        let mut cmd = mk();
        cmd.args(["submit", "--repo", &repo_s, "--judge", j]);
        cmd.args(["--parent", parent, "--candidate", candidate]);
        cmd.args(["--label", label, "--wait"]);
        if !fwd.is_empty() {
            cmd.arg("--").args(&fwd);
        }
        let out = spawn_retrying_busy(&mut cmd, 20, Duration::from_millis(50))
            .and_then(|ch| ch.wait_with_output())
            .map_err(|e| format!("running {}: {e}", cli.display()))?;
        let so = String::from_utf8_lossy(&out.stdout);
        let se = String::from_utf8_lossy(&out.stderr);
        eprint!("{se}");
        print!("{so}");
        let job_id = job_id_of(&so, &se);
        let tag = job_id.as_deref().unwrap_or("unknown");
        let last = so.lines().last().or_else(|| se.lines().last());
        let sum = last.map_or_else(|| format!("exit {:?}", out.status.code()), str::to_string);
        note = format!("; gogate {tag} ({sum})");
        let mut parsed = ParsedLog::default();
        if let Some(id) = &job_id
            && let Ok(o) = mk().args(["logs", "--repo", &repo_s, id]).output()
            && o.status.success()
        {
            parsed = parse_log(&String::from_utf8_lossy(&o.stdout));
        }
        let has = |id: &String| parsed.rows.iter().any(|r| &r.0 == id);
        let miss = checks.iter().find(|(id, on)| *on && !has(id));
        let fail = parsed.rows.iter().any(|r| r.1 == Status::Fail);
        match out.status.code() {
            Some(0) if fail => Err(format!("gogate {tag} exited 0 with failing rows")),
            Some(0) if miss.is_some() => Err(format!("gogate {tag} missing {}", miss.unwrap().0)),
            Some(0) | Some(1) => {
                for (c, s, d) in parsed.rows {
                    let is_id = IDENTITY.contains(&c.as_str());
                    if is_id && let Some(l) = report.rows.iter_mut().find(|r| r.0 == c) {
                        if s == Status::Fail {
                            l.1 = Status::Fail;
                        }
                        l.2 = format!("{}; remote: {d}", l.2);
                    } else {
                        report.rows.push((c, s, d));
                    }
                }
                report.timings.extend(parsed.timings);
                if out.status.code() == Some(1) && !report.failed() {
                    return Err(format!("gogate {tag} failed: {sum}"));
                }
                Ok(())
            }
            other => Err(format!("gogate {tag} exit {other:?}: {sum}")),
        }
    });
    if let Err(reason) = res {
        for (id, on) in checks.iter().filter(|c| !IDENTITY.contains(&c.0.as_str())) {
            let (st, msg) = match on {
                true => (Status::Fail, format!("gogate: {reason}")),
                false => (Status::Skip, "SKIP (inactive)".into()),
            };
            report.rows.push((id.clone(), st, msg));
        }
    }
    if let Some(e) = report.rows.iter_mut().find(|r| r.0 == "env") {
        let a = match &judged {
            Ok((j, t)) => {
                format!("judge {j}, {TRUSTED_URL} {TRUSTED_REF} at {t} (epoch {GATE_EPOCH})")
            }
            Err(err) => format!("judge unresolved: {err}"),
        };
        e.2 = format!("{}{note}; {a}", e.2);
    }
}
