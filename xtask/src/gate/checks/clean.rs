use crate::gate::git::{git, resolve};
use crate::gate::report::{Report, Status};
use std::path::Path;

pub fn check(report: &mut Report, repo: &Path, candidate: &str) {
    let (head, cand) = (resolve(repo, "HEAD"), resolve(repo, candidate));
    let dirty = if cand.is_ok() && cand.as_ref().ok() == head.as_ref().ok() {
        git(repo, &["status", "--porcelain"])
    } else {
        Ok(String::new())
    };
    match (resolve(repo, candidate), dirty) {
        (Err(e), _) | (_, Err(e)) => {
            report.add("clean", Status::Fail, &format!("{candidate}: {e:#}"))
        }
        (Ok(_), Ok(d)) if !d.trim().is_empty() => report.add(
            "clean",
            Status::Fail,
            &format!("uncommitted changes:\n{}", d.trim_end()),
        ),
        _ => report.add(
            "clean",
            Status::Pass,
            "candidate is a commit and the tree is clean",
        ),
    }
}
