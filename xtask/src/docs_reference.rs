//! The generated reference pages: `agent/command-line.md` from `linterna --help` and `agent/mcp-tools.md` from the
//! MCP server's tool list, so neither is typed by hand.

use serde_json::Value;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

/// The subcommand names in a `--help` text's `Commands:` section, without `help`.
pub fn parse_commands(help: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_cmds = false;
    for l in help.lines() {
        if l == "Commands:" {
            in_cmds = true;
        } else if in_cmds && l.starts_with("  ") {
            let name = l.split_whitespace().next().unwrap_or("");
            if name != "help" {
                out.push(name.to_string());
            }
        } else if in_cmds {
            break;
        }
    }
    out
}

fn front_matter(title: &str, weight: u32, description: &str, version: &str) -> String {
    format!(
        "---\ntitle: \"{title}\"\nweight: {weight}\ndescription: \"{description}\"\nengine_version: \"{version}\"\n---\n\n"
    )
}

/// The command line page: one section per command, each with its `--help` text.
pub fn render_cli(version: &str, helps: &[(String, String)]) -> String {
    let mut out = front_matter(
        "Command line reference",
        30,
        "Every linterna command and its options, as the program prints them.",
        version,
    );
    out.push_str("This page is generated from the program's own `--help` text, so it matches this version exactly.\n\n");
    for (name, help) in helps {
        out.push_str(&format!(
            "## {name}\n\n```text\n{}\n```\n\n",
            help.trim_end()
        ));
    }
    out.trim_end().to_string() + "\n"
}

/// A JSON Schema property's type, in words: `string`, `integer or null`, a referenced name, or `any`.
fn type_of(v: &Value) -> String {
    match &v["type"] {
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(" or "),
        _ => {
            if let Some(r) = v["$ref"].as_str() {
                return r.rsplit('/').next().unwrap_or("any").to_string();
            }
            let alts = v
                .get("anyOf")
                .or_else(|| v.get("oneOf"))
                .and_then(Value::as_array);
            match alts {
                Some(a) => a.iter().map(type_of).collect::<Vec<_>>().join(" or "),
                None => "any".to_string(),
            }
        }
    }
}

fn one_line(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace('|', "\\|")
}

/// The MCP tools page: the server's instructions, then one section per tool with its parameters.
pub fn render_mcp(version: &str, instructions: &str, tools: &Value) -> String {
    let mut out = front_matter(
        "MCP tools",
        20,
        "The tools the linterna MCP server offers and the parameters of each.",
        version,
    );
    out.push_str("This page is generated from the running server's tool list, so it matches this version exactly.\n\n");
    out.push_str(&format!(
        "## What the server tells a client\n\n{}\n\n",
        one_line(instructions).replace("\\|", "|")
    ));
    for t in tools.as_array().into_iter().flatten() {
        let name = t["name"].as_str().unwrap_or("?");
        out.push_str(&format!(
            "## {name}\n\n{}\n\n",
            one_line(t["description"].as_str().unwrap_or(""))
        ));
        let props = t["inputSchema"]["properties"].as_object();
        if props.is_none_or(|p| p.is_empty()) {
            out.push_str("No parameters.\n\n");
            continue;
        }
        let required: Vec<&str> = t["inputSchema"]["required"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        out.push_str("| Parameter | Type | Required | Description |\n|---|---|---|---|\n");
        for (k, v) in props.into_iter().flatten() {
            let req = if required.contains(&k.as_str()) {
                "yes"
            } else {
                "no"
            };
            let desc = one_line(v["description"].as_str().unwrap_or(""));
            out.push_str(&format!("| `{k}` | {} | {req} | {desc} |\n", type_of(v)));
        }
        out.push('\n');
    }
    out.trim_end().to_string() + "\n"
}

/// Runs `program args` and returns its stdout, failing with its stderr.
fn capture(program: &Path, args: &[&str], cwd: &Path) -> anyhow::Result<String> {
    let out = Command::new(program).args(args).current_dir(cwd).output()?;
    anyhow::ensure!(
        out.status.success(),
        "{} {args:?}: {}",
        program.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// `linterna --help` and the help of every command under it, as `(name, text)` pairs.
pub fn cli_helps(bin: &Path, cwd: &Path) -> anyhow::Result<Vec<(String, String)>> {
    let root = capture(bin, &["--help"], cwd)?;
    let mut out = vec![("linterna".to_string(), root.clone())];
    for c in parse_commands(&root) {
        out.push((format!("linterna {c}"), capture(bin, &[&c, "--help"], cwd)?));
    }
    Ok(out)
}

/// The server's instructions and tool list, from a real `linterna mcp` run over stdio.
pub fn mcp_tools(bin: &Path, cwd: &Path) -> anyhow::Result<(String, Value)> {
    let mut child = Command::new(bin)
        .args(["mcp", "--root"])
        .arg(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let msgs = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"docs","version":"0"}}}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
    ];
    let mut stdin = child.stdin.take().unwrap();
    for m in msgs {
        writeln!(stdin, "{m}")?;
    }
    drop(stdin);
    let out = child.wait_with_output()?;
    let (mut instructions, mut tools) = (String::new(), Value::Null);
    for l in String::from_utf8_lossy(&out.stdout).lines() {
        let v: Value = serde_json::from_str(l)?;
        match v["id"].as_i64() {
            Some(1) => {
                instructions = v["result"]["instructions"]
                    .as_str()
                    .unwrap_or("")
                    .to_string()
            }
            Some(2) => tools = v["result"]["tools"].clone(),
            _ => {}
        }
    }
    anyhow::ensure!(tools.is_array(), "the MCP server did not answer tools/list");
    Ok((instructions, tools))
}

/// What the program at a tag says about itself.
pub struct Reference {
    /// The generated pages as `(path relative to the site, text)`.
    pub pages: Vec<(String, String)>,
    /// `--help` of `linterna` and each command, then of `cargo xtask` and each of its commands.
    pub linterna: Vec<(String, String)>,
    pub xtask: Vec<(String, String)>,
}

/// `cargo xtask --help` and the help of each of its commands, run in the tree.
fn xtask_helps(tree: &Path, target: &Path) -> anyhow::Result<Vec<(String, String)>> {
    let run = |args: &[&str]| {
        let out = Command::new("cargo")
            .args(["run", "-q", "-p", "xtask", "--"])
            .args(args)
            .env("CARGO_TARGET_DIR", target)
            .current_dir(tree)
            .output()?;
        anyhow::ensure!(
            out.status.success(),
            "cargo xtask {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        Ok::<_, anyhow::Error>(String::from_utf8_lossy(&out.stdout).into_owned())
    };
    let root = run(&["--help"])?;
    let mut out = vec![("cargo xtask".to_string(), root.clone())];
    for c in parse_commands(&root) {
        out.push((format!("cargo xtask {c}"), run(&[&c, "--help"])?));
    }
    Ok(out)
}

/// Builds `linterna` in the tree and reads what it and `cargo xtask` print.
pub fn generate(tree: &Path, version: &str) -> anyhow::Result<Reference> {
    let target = crate::docs_cache::build_dir(tree).unwrap_or_else(|| tree.join("target"));
    let st = Command::new("cargo")
        .args(["build", "--release", "-p", "app", "--bin", "linterna"])
        .env("CARGO_TARGET_DIR", &target)
        .current_dir(tree)
        .env_remove("RUSTFLAGS")
        .status()?;
    anyhow::ensure!(
        st.success(),
        "building linterna in {} failed",
        tree.display()
    );
    let bin = target.join("release/linterna");
    let linterna = cli_helps(&bin, tree)?;
    let (instructions, tools) = mcp_tools(&bin, tree)?;
    let pages = vec![
        (
            "agent/command-line.md".to_string(),
            render_cli(version, &linterna),
        ),
        (
            "agent/mcp-tools.md".to_string(),
            render_mcp(version, &instructions, &tools),
        ),
    ];
    Ok(Reference {
        pages,
        linterna,
        xtask: xtask_helps(tree, &target)?,
    })
}

/// Problems for every generated page that is missing from `site` or differs from what the program produces now.
pub fn drift(site: &Path, generated: &[(String, String)]) -> Vec<String> {
    generated
        .iter()
        .filter(|(rel, text)| std::fs::read_to_string(site.join(rel)).ok().as_ref() != Some(text))
        .map(|(rel, _)| {
            format!("{rel}: differs from the generated page (run `cargo xtask docs reference`)")
        })
        .collect()
}
