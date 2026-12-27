use std::process::{Command, Stdio};

/// Opens `url`, which [`crate::address::safe`] accepts, in the player's browser. No shell reads it.
pub fn open(url: &str) -> Result<(), String> {
    let (program, first) = match std::env::consts::OS {
        "macos" => ("/usr/bin/open", None),
        "windows" => ("rundll32.exe", Some("url.dll,FileProtocolHandler")),
        "linux" => ("xdg-open", None),
        other => return Err(format!("no way to open one on {other}")),
    };
    let mut command = Command::new(program);
    command.args(first).arg(url).stdin(Stdio::null());
    let mut child = command
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{program}: {e}"))?;
    // Some stay until the browser closes, and one that has ended must be waited for.
    std::thread::spawn(move || child.wait());
    Ok(())
}
