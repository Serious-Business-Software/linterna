use anyhow::Result;
use std::path::Path;
use std::time::Instant;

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
    /// Wall seconds per row (the time since the previous row, or since `start_clock`), plus noted extras.
    pub timings: Vec<(String, f64)>,
    started: Option<Instant>,
    last: Option<Instant>,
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
        let now = Instant::now();
        let since = self.last.map_or(0.0, |t| (now - t).as_secs_f64());
        self.timings.push((check.into(), since));
        self.started.get_or_insert(now);
        self.last = Some(now);
    }

    /// Adds a row with a wall time measured by a worker (the parallel stage), rather than since the previous row.
    pub fn add_timed(&mut self, check: &str, status: Status, detail: &str, seconds: f64) {
        println!(
            "[{}] {check}: {detail}",
            format!("{status:?}").to_uppercase()
        );
        self.rows.push((check.into(), status, detail.into()));
        self.timings.push((check.into(), seconds.max(0.0)));
        let now = Instant::now();
        self.started.get_or_insert(now);
        self.last = Some(now);
    }

    /// Starts the clock the first row's time and the total are measured from.
    pub fn start_clock(&mut self) {
        self.started = Some(Instant::now());
        self.last = self.started;
    }

    /// Records a time that is not a check row, such as the wait for the gate lock.
    pub fn note_time(&mut self, what: &str, seconds: f64) {
        self.timings.push((what.into(), seconds));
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
        out += "\n## Timing\n\n| check | seconds |\n|---|---|\n";
        let total = self.started.map_or(0.0, |t| t.elapsed().as_secs_f64());
        for (what, secs) in self.timings.iter().chain([&("total".to_string(), total)]) {
            out += &format!("| {} | {secs:.1} |\n", what.replace('|', "\\|"));
        }
        out += &format!("\n{}\n", self.verdict(tier));
        std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
        Ok(std::fs::write(path, out)?)
    }
}
