use anyhow::Result;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Pass,
    Fail,
    Skip,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    Step,
    Full,
}

#[derive(Default)]
pub struct Report {
    pub rows: Vec<(String, Status, String)>,
}

/// A detail as one table cell: `|`, newlines and carriage returns escaped.
fn escape(detail: &str) -> String {
    detail
        .replace('|', "\\|")
        .replace('\r', "\\r")
        .replace('\n', "\\n")
}

impl Report {
    pub fn add(&mut self, check: &str, status: Status, detail: &str) {
        println!(
            "[{}] {check}: {detail}",
            format!("{status:?}").to_uppercase()
        );
        self.rows.push((check.into(), status, detail.into()));
    }

    pub fn failed(&self) -> bool {
        self.rows.iter().any(|r| r.1 == Status::Fail)
    }

    pub fn verdict(&self, tier: Tier) -> &'static str {
        match (self.failed(), tier) {
            (true, _) => "GATE: FAIL",
            (false, Tier::Step) => "GATE: PASS (step tier)",
            (false, Tier::Full) => "GATE: PASS (full tier)",
        }
    }

    pub fn write(&self, path: &Path, tier: Tier) -> Result<()> {
        let mut out = String::from("# Gate report\n\n| check | status | detail |\n|---|---|---|\n");
        for (check, status, detail) in &self.rows {
            let status = format!("{status:?}").to_uppercase();
            out += &format!("| {check} | {status} | {} |\n", escape(detail));
        }
        out += &format!("\n{}\n", self.verdict(tier));
        std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
        Ok(std::fs::write(path, out)?)
    }
}
