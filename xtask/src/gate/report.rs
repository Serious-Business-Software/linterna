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

/// One log line with a wall time: `[time] 12.3 s <what>`.
pub fn timed_line(what: &str, seconds: f64) -> String {
    format!("[time] {seconds:.1} s {what}")
}

/// A command's log label: the program and its arguments, then the checkout it ran in (the last path component, such
/// as `gate-<sha>` or `gate-answer-<sha>`), so parent, candidate and answer-key runs can be told apart.
pub fn command_label(program: &str, args: &[&str], dir: &Path) -> String {
    let checkout = dir.file_name().map(|n| n.to_string_lossy().into_owned());
    format!(
        "{program} {} (in {})",
        args.join(" "),
        checkout.unwrap_or_default()
    )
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

    /// The timing table as log lines (`[time] <seconds> s <check>`), total last, so a gate's log shows where its time
    /// went without the report file, which the gate server deletes with the job.
    pub fn timing_lines(&self) -> Vec<String> {
        let total = self.started.map_or(0.0, |t| t.elapsed().as_secs_f64());
        let total = ("total".to_string(), total);
        self.timings
            .iter()
            .chain([&total])
            .map(|(what, secs)| timed_line(what, *secs))
            .collect()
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
