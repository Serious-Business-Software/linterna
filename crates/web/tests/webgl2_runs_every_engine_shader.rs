//! Conformance test 35 of the render contract: the web build, in headless Chrome with WebGPU turned off, makes every
//! built-in post pipeline and a game's custom material and pass on WebGL2, so each reaches `ready` with no fallback
//! and nothing on the console, and its frame is Filtered against the same frame drawn natively. It needs a browser,
//! so it is Local: it runs only with `LINTERNA_LOCAL_TESTS` set (Chrome's headless shell from `LINTERNA_CHROME`, or
//! Playwright's), and it also prints the frame benchmark on WebGL2 at 1280 by 720 (test 37). The shared scene is
//! checked everywhere.

use game::render::Quality;
use render::bench::{LOCAL_ENV, local};
use render::capture::Capturer;
use render::compare::{Class, check};
use render::compose::GameFrame;
use render::readback::RgbaImage;
use render::shader::{ShaderSet, ShaderState};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use web::render_check::{AMBIENT, BACKGROUND, CANVAS_ID, SHADERS, SIZE, hex, plan, scene, view};

#[test]
fn the_checked_shaders_pass_their_checks_and_pixels_round_trip() {
    for (name, state) in ShaderSet::new(SHADERS).status() {
        assert_eq!(state, ShaderState::Ready, "{name}");
    }
    assert_eq!(hex(&[0, 15, 255]), "000fff");
    assert_eq!(unhex("000fff"), Some(vec![0, 15, 255]));
    assert_eq!(unhex("0g"), None);
    assert_eq!(CANVAS_ID, "render-check");
    let native = native_frame();
    assert_eq!([native.width, native.height], SIZE);
}

/// The checked frame drawn here, at the tier WebGL2 starts at.
fn native_frame() -> RgbaImage {
    let mut capturer = Capturer::with_shaders(SHADERS, Some(Quality::Reduced)).expect("gpu");
    let (list, plan) = (scene(), plan());
    let frame = GameFrame::still(&list, &plan, view(), Some(BACKGROUND), AMBIENT, 30, 60);
    let (image, report) = capturer.capture_frame(&frame, SIZE).expect("capture");
    assert!(
        report.fallbacks.is_empty() && report.warnings.is_empty(),
        "{report:?}"
    );
    image
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn run(cmd: &mut Command, what: &str) {
    let status = cmd.status().unwrap_or_else(|e| panic!("{what}: {e}"));
    assert!(status.success(), "{what} failed: {status}");
}

/// Builds the web library into `out` with its JavaScript glue, in a target directory of its own.
fn build(out: &Path) {
    let target = root().join("target/render-check");
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let args = [
        "rustc",
        "-p",
        "web",
        "--lib",
        "--release",
        "--target",
        "wasm32-unknown-unknown",
    ];
    let mut c = Command::new(cargo);
    c.current_dir(root())
        .args(args)
        .args(["--crate-type", "cdylib"]);
    run(
        c.env("CARGO_TARGET_DIR", &target),
        "building the web library",
    );
    let wasm = target.join("wasm32-unknown-unknown/release/web.wasm");
    let mut b = Command::new("wasm-bindgen");
    b.args([
        "--target",
        "web",
        "--no-typescript",
        "--out-name",
        "check",
        "--out-dir",
    ]);
    run(b.arg(out).arg(wasm), "wasm-bindgen");
    let page = format!(
        "<!doctype html><canvas id=\"{CANVAS_ID}\" width=\"320\" height=\"180\"></canvas>\n<script type=\"module\">\nimport init, {{ render_check }} from './check.js';\nawait init();\nconst report = await render_check();\nawait fetch('/report', {{ method: 'POST', body: report }});\n</script>\n"
    );
    std::fs::write(out.join("index.html"), page).expect("the page");
}

fn chrome() -> PathBuf {
    if let Some(p) = std::env::var_os("LINTERNA_CHROME") {
        return PathBuf::from(p);
    }
    let home = PathBuf::from(std::env::var_os("HOME").expect("HOME"));
    let cache = home.join("Library/Caches/ms-playwright");
    let mut found: Vec<PathBuf> = std::fs::read_dir(&cache)
        .map(|d| d.filter_map(Result::ok).map(|e| e.path()).collect())
        .unwrap_or_default();
    found.sort();
    let shell = found
        .iter()
        .rev()
        .find(|p| p.to_string_lossy().contains("chromium_headless_shell"))
        .expect("Chrome's headless shell (set LINTERNA_CHROME)");
    shell.join("chrome-headless-shell-mac-arm64/chrome-headless-shell")
}

/// Answers one request on `stream`: a file of `dir` for a GET, or a POST to `/report`, whose body goes to `reports`.
fn answer(stream: std::net::TcpStream, dir: &Path, reports: &std::sync::mpsc::Sender<String>) {
    use std::io::{BufRead, BufReader, Read, Write};
    let mut reader = BufReader::new(stream);
    let mut first = String::new();
    let _ = reader.read_line(&mut first);
    let mut length = 0;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
            break;
        }
        let lower = line.to_ascii_lowercase();
        if let Some(v) = lower.strip_prefix("content-length:") {
            length = v.trim().parse().unwrap_or(0);
        }
    }
    let mut parts = first.split_whitespace();
    let (method, path) = (parts.next().unwrap_or(""), parts.next().unwrap_or("/"));
    let (status, kind, body) = if method == "POST" && path == "/report" {
        let mut body = vec![0; length];
        let _ = reader.read_exact(&mut body);
        let _ = reports.send(String::from_utf8_lossy(&body).into_owned());
        ("200 OK", "text/plain", Vec::new())
    } else {
        let name = path.trim_start_matches('/');
        let name = if name.is_empty() { "index.html" } else { name };
        let kind = match name.rsplit('.').next() {
            Some("html") => "text/html",
            Some("js") => "text/javascript",
            Some("wasm") => "application/wasm",
            _ => "application/octet-stream",
        };
        match std::fs::read(dir.join(name)) {
            Ok(bytes) if !name.contains("..") => ("200 OK", kind, bytes),
            _ => ("404 Not Found", "text/plain", Vec::new()),
        }
    };
    let mut stream = reader.into_inner();
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&body);
}

/// Serves `dir` on a free local port and loads the page in headless Chrome with WebGPU off, in real time (virtual
/// time would stop the benchmark clock), until the page posts its report, giving the report.
fn report(dir: &Path) -> serde_json::Value {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a local port");
    let port = listener.local_addr().expect("the port").port();
    let (reports, received) = std::sync::mpsc::channel();
    let root = dir.to_path_buf();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            answer(stream, &root, &reports);
        }
    });
    let profile = dir.join("profile");
    let mut browser = Command::new(chrome())
        .args([
            "--headless",
            "--disable-features=WebGPU",
            "--use-angle=swiftshader",
            "--enable-unsafe-swiftshader",
            "--no-first-run",
        ])
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg(format!("http://127.0.0.1:{port}/index.html"))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("headless Chrome");
    let text = received.recv_timeout(std::time::Duration::from_secs(180));
    let _ = browser.kill();
    let _ = browser.wait();
    let text = text.expect("the page posted no report within 3 minutes");
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

#[test]
fn webgl2_runs_every_engine_shader() {
    if !local() {
        eprintln!(
            "webgl2_runs_every_engine_shader: Local, skipped (set {LOCAL_ENV}=1 on this Mac)"
        );
        return;
    }
    let dir = root().join("target/render-check/www");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the page directory");
    build(&dir);
    let r = report(&dir);
    assert!(r.get("error").is_none(), "{r}");
    println!(
        "backend {} on {}, quality {}",
        r["backend"], r["adapter"], r["quality"]
    );
    assert_eq!(
        r["backend"], "Gl",
        "WebGPU is off, so the browser runs WebGL2"
    );
    assert_eq!(r["quality"], "reduced");
    let states = r["states"].as_array().expect("states");
    for s in states {
        println!("  {} {}", s[0], s[1]);
        assert_eq!(s[1], "ready", "{}", s[0]);
    }
    assert!(
        states.len() >= 12,
        "every built-in, the material and the pass"
    );
    assert_eq!(r["fallbacks"], serde_json::json!([]));
    assert_eq!(
        r["messages"],
        serde_json::json!([]),
        "nothing on the console"
    );
    println!("WebGL2 plan resolution {} ms", r["resolve_ms"]);
    for t in r["timings"].as_array().expect("timings") {
        println!(
            "  WebGL2 1280x720 {:<10} frame {} ms  pass {} ms",
            t[0], t[1], t[2]
        );
    }
    let pixels = unhex(r["pixels"].as_str().expect("pixels")).expect("hex pixels");
    let web = RgbaImage {
        width: SIZE[0],
        height: SIZE[1],
        pixels,
    };
    let native = native_frame();
    if let Err(e) = check(&web, &native, Class::Filtered) {
        let _ = web.write_png(&dir.join("webgl2.png"));
        let _ = native.write_png(&dir.join("native.png"));
        panic!("the WebGL2 frame is not Filtered against the native one: {e}");
    }
}

/// The bytes of `hex`, or `None` when it is not whole pairs of hexadecimal digits.
fn unhex(hex: &str) -> Option<Vec<u8>> {
    let pairs = hex.as_bytes().chunks(2);
    pairs
        .map(|p| u8::from_str_radix(std::str::from_utf8(p).ok()?, 16).ok())
        .collect()
}
