//! The web build draws shadows of point and spot lights on WebGL2 in headless Chrome, as they are drawn natively
//! (lamp shadows contract, test 10). It needs a browser, so that part runs only with `LINTERNA_LOCAL_TESTS` set, and
//! with Chrome in `LINTERNA_CHROME`. What the scene looks like is checked everywhere.

use game::DrawList;
use game::render::Quality;
use render::bench::{LOCAL_ENV, local};
use render::capture::Capturer;
use render::compare::diff;
use render::readback::RgbaImage;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Sender, channel};
use web::render_check::lamps::{FRAMES, lamp_scene};
use web::render_check::{CANVAS_ID, SIZE};

/// The frames drawn here, each by itself, at the quality that WebGL2 has.
fn native() -> Vec<RgbaImage> {
    let mut cap = Capturer::with_shaders(&[], Some(Quality::Reduced)).expect("gpu");
    let mut draw = |which| cap.capture_3d(&lamp_scene(which), &DrawList::default(), SIZE);
    FRAMES.map(|which| draw(which).expect("capture")).into()
}

/// The green of a place on the floor, in tenths of a unit from its middle. The camera is 8 units above it.
fn floor(picture: &RgbaImage, [x, z]: [i32; 2]) -> i32 {
    let high = f64::from(SIZE[1]) / 2.0;
    let scale = high / (80.0 * 30f64.to_radians().tan());
    let across = f64::from(SIZE[0]) / 2.0 + f64::from(x) * scale;
    let down = high + f64::from(z) * scale;
    let pixel = down as usize * SIZE[0] as usize + across as usize;
    i32::from(picture.pixels[pixel * 4 + 1])
}

/// Behind the wall and behind the post it gets dark with shadows, and in front of both it stays as bright.
fn has_shadows(frames: &[RgbaImage]) {
    let [without, with] = [&frames[0], &frames[1]];
    for (behind, before) in [([-22, 0], [-40, 0]), ([20, -5], [20, 8])] {
        let lost = |place| floor(without, place) - floor(with, place);
        assert!(lost(behind) > 30, "{behind:?} lost {}", lost(behind));
        assert!(lost(before).abs() <= 2, "{before:?} lost {}", lost(before));
    }
}

#[test]
fn a_wall_and_a_post_keep_the_light_of_lamps_off_the_floor() {
    has_shadows(&native());
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn run(cmd: &mut Command) {
    let status = cmd.status().unwrap_or_else(|e| panic!("{cmd:?}: {e}"));
    assert!(status.success(), "{cmd:?}: {status}");
}

/// Builds the web library with its 3D part, and a page that runs the check, into `out`. It has a target directory of its
/// own, since the other check builds the same file without 3D.
fn build(out: &Path) {
    let target = root().join("target/lamp-check");
    let wasm = "wasm32-unknown-unknown";
    let mut cargo = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    cargo.args(["rustc", "-p", "web", "--lib", "--release", "--target", wasm]);
    cargo.args(["--no-default-features", "--features", "d3"]);
    cargo.args(["--crate-type", "cdylib"]).current_dir(root());
    run(cargo.env("CARGO_TARGET_DIR", &target));
    let mut bind = Command::new("wasm-bindgen");
    bind.args(["--target", "web", "--no-typescript", "--out-name", "check"]);
    bind.arg("--out-dir").arg(out);
    run(bind.arg(target.join(wasm).join("release/web.wasm")));
    let page = format!(
        "<!doctype html><canvas id=\"{CANVAS_ID}\" width=\"320\" height=\"180\"></canvas>
<script type=\"module\">
let body;
try {{
    const check = await import('./check.js');
    await check.default();
    body = await check.lamp_check();
}} catch (e) {{
    body = JSON.stringify({{ error: String(e) }});
}}
await fetch('/report', {{ method: 'POST', body }});
</script>"
    );
    std::fs::write(out.join("index.html"), page).expect("the page");
}

/// Answers a request with a file of `dir`, or hands on the report that it brings.
fn answer(stream: TcpStream, dir: &Path, reports: &Sender<String>) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream);
    let (mut first, mut length) = (String::new(), 0);
    reader.read_line(&mut first)?;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line.trim().is_empty() {
            break;
        }
        if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            length = v.trim().parse().unwrap_or(0);
        }
    }
    let (kind, body) = match first.split(' ').nth(1).unwrap_or("/") {
        "/report" => {
            let mut body = vec![0; length];
            reader.read_exact(&mut body)?;
            let _ = reports.send(String::from_utf8_lossy(&body).into_owned());
            ("text/plain", Vec::new())
        }
        "/check.js" => ("text/javascript", std::fs::read(dir.join("check.js"))?),
        "/check_bg.wasm" => (
            "application/wasm",
            std::fs::read(dir.join("check_bg.wasm"))?,
        ),
        _ => ("text/html", std::fs::read(dir.join("index.html"))?),
    };
    let length = body.len();
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
    );
    let mut stream = reader.into_inner();
    stream.write_all(head.as_bytes())?;
    stream.write_all(&body)
}

/// What the page in `dir` reports, from a Chrome of its own without a window and without WebGPU.
fn report(dir: &Path) -> serde_json::Value {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a local port");
    let port = listener.local_addr().expect("the port").port();
    let (reports, received) = channel();
    let files = dir.to_path_buf();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let _ = answer(stream, &files, &reports);
        }
    });
    let chrome = std::env::var_os("LINTERNA_CHROME").expect("Chrome in LINTERNA_CHROME");
    let mut browser = Command::new(chrome)
        .args(["--headless", "--disable-features=WebGPU", "--no-first-run"])
        .args(["--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
        .arg(format!("--user-data-dir={}", dir.join("profile").display()))
        .arg(format!("http://127.0.0.1:{port}/"))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("headless Chrome");
    let text = received.recv_timeout(std::time::Duration::from_secs(120));
    let _ = browser.kill();
    let _ = browser.wait();
    let text = text.expect("the page posted no report within 2 minutes");
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

fn picture(hex: &str) -> RgbaImage {
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex");
    RgbaImage {
        width: SIZE[0],
        height: SIZE[1],
        pixels: (0..hex.len()).step_by(2).map(byte).collect(),
    }
}

#[test]
fn webgl2_draws_shadows_of_lamps() {
    if !local() {
        eprintln!("webgl2_draws_shadows_of_lamps: Local, skipped (set {LOCAL_ENV}=1 on this Mac)");
        return;
    }
    let dir = root().join("target/lamp-check/www");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the page directory");
    build(&dir);
    let report = report(&dir);
    assert!(report.get("error").is_none(), "{}", report["error"]);
    assert_eq!(report["backend"], "Gl");
    assert_eq!(report["errors"], serde_json::json!([]));
    let frames = report["frames"].as_array().expect("frames");
    let pictures: Vec<RgbaImage> = frames
        .iter()
        .map(|f| picture(f["pixels"].as_str().expect("pixels")))
        .collect();
    let count = |i: usize, what: &str| frames[i][what].as_u64().expect("a count");
    let native = native();
    for (i, (web, native)) in pictures.iter().zip(&native).enumerate() {
        let apart = diff(web, native).expect("the same size");
        let [lamps, drawn, kept] = ["lamps", "drawn", "kept"].map(|what| count(i, what));
        println!("frame {i}: {lamps} lamps, {drawn} maps drawn, {kept} kept, {apart:?}");
        let _ = web.write_png(&dir.join(format!("webgl2-{i}.png")));
        let _ = native.write_png(&dir.join(format!("native-{i}.png")));
    }
    has_shadows(&pictures);
    assert_eq!([0, 1, 2, 3].map(|i| count(i, "lamps")), [0, 2, 2, 2]);
    // What stands still keeps its maps, and the picture with them is the same.
    assert_eq!(count(2, "drawn"), 0);
    assert!(count(2, "kept") > 0 && count(3, "kept") > 0 && count(3, "drawn") > 0);
    assert!(pictures[1].pixels == pictures[2].pixels);
    for (web, native) in pictures.iter().zip(&native) {
        let apart = diff(web, native).expect("the same size");
        assert!(apart.within_4 >= 0.98, "{apart:?}");
        assert!(apart.mean.iter().all(|m| *m <= 1.0), "{apart:?}");
    }
}
