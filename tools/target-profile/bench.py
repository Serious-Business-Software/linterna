"""Collect target measurements separately from the budget gate."""
import argparse
import base64
import gzip
import math
import json
import re
import statistics
import subprocess
import sys
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "handheld-profile"))
from footprint import package, emulator, within

TARGET = HERE / "target"


def web(chrome, runs, scale=False, *, warmup=False):
    bundle = TARGET / ("scale" if scale else "web")
    js = (bundle / "target_profile.js").read_bytes()
    wasm = (bundle / "target_profile_bg.wasm").read_bytes()
    page = b'<body><script type="module">' + js + b"""
const raw = Uint8Array.from(atob('""" + base64.b64encode(wasm) + b"""'), c => c.charCodeAt(0));
const mod = initSync({module: raw});
if(!crossOriginIsolated) throw Error('clock isolation unavailable');
const initial = mod.memory.buffer.byteLength;
const result = JSON.parse(measure());
result.linear_bytes = mod.memory.buffer.byteLength;
result.growth_bytes = result.linear_bytes - initial;
document.body.textContent = JSON.stringify(result);
</script>"""

    if warmup:
        # Give Wasm tiering a full workload before measuring either case.
        page = page.replace(b"const initial =", b"measure(); const initial =")
    if scale:
        page = page.replace(b"JSON.parse(measure())", b"JSON.parse(scaling())")

    class Page(BaseHTTPRequestHandler):
        def do_GET(self):
            if self.path != "/":
                self.send_response(204)
                self.end_headers()
                return
            self.send_response(200)
            self.send_header("Content-Type", "text/html")
            self.send_header("Cross-Origin-Opener-Policy", "same-origin")
            self.send_header("Cross-Origin-Embedder-Policy", "require-corp")
            self.end_headers()
            self.wfile.write(page)

        def log_message(self, *_):
            pass

    samples = []
    with ThreadingHTTPServer(("127.0.0.1", 0), Page) as server, tempfile.TemporaryDirectory() as profile:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            for _ in range(runs):
                html = subprocess.check_output([
                    chrome, "--headless", "--disable-gpu", "--no-first-run",
                    "--user-data-dir=" + profile, "--dump-dom",
                    f"http://127.0.0.1:{server.server_port}/"
                ], text=True, timeout=90)
                samples.append(json.loads(html.split("<body>", 1)[1].split("</body>", 1)[0]))
        finally:
            server.shutdown()
    if scale:
        return samples
    return summarize(samples, bundle_bytes=len(js)+len(wasm),
                     gzip_bytes=sum(len(gzip.compress(b, mtime=0)) for b in (wasm, js)))


def summarize(samples, **sizes):
    first = samples[0]
    metrics = dict(sizes)
    for key in first:
        values = [r[key] for r in samples]
        if key.startswith("frame_"):
            metrics[key] = statistics.median(values)
        elif key.endswith("_bytes"):
            metrics[key] = max(values)
        elif any(v != first[key] for v in values):
            raise ValueError("inconsistent " + key)
        else:
            metrics[key] = first[key]
    return dict(metrics=metrics, runs=samples)


def playdate(pdx, recording):
    text = recording.read_text()
    metrics = dict(package(pdx), **emulator(text))
    row = next(line for line in text.splitlines() if line.startswith("all "))
    values = re.findall(r"(\d+\.\d+) (?:on average|median|in 99|at most)", row)
    for field, number in zip(("mean", "median", "p99", "max"), values, strict=True):
        metrics[field + "_instructions"] = round(float(number)*1e6)
    return dict(metrics=metrics)


def mobile(triple, command, runs):
    binary = TARGET / triple / "release/target-profile"
    size = binary.stat().st_size
    if not command:
        return dict(metrics=dict(executable_bytes=size))
    return summarize([json.loads(subprocess.check_output([*command, str(binary)], timeout=60))
                      for _ in range(runs)], executable_bytes=size)


def check(data, limits, fishing=False):
    failures = []
    if not limits:
        return ["empty budgets"]
    for name, caps in limits.items():
        metrics = data.get(name, {}).get("metrics", {})
        if not caps or not metrics:
            failures.append(f"{name} missing metrics or limits")
        if name in ("ios_sim", "web", "android_device", "ios_device"):
            golden = {"ticks": 1260, "frames": 1200, "shows": 1260,
                      "state": [3878720925, 3767875801], "pixels": 27800542}
            if fishing:
                golden.update(state=[1271540039, 926742370], pixels=1669180861)
            if any(metrics.get(k) != v for k, v in golden.items()):
                failures.append(name + " fixture mismatch")
        if name == "playdate" and metrics.get("frames") != 4600:
            failures.append("incomplete Playdate recording")
        for key, cap in caps.items():
            if not within(metrics, {key: cap}) or not math.isfinite(metrics[key]) or metrics[key] < 0:
                failures.append(f"{name}.{key} = {metrics.get(key, 'missing')} (limit {cap})")
    return failures


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--chrome", default="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
    parser.add_argument("--sim")
    parser.add_argument("--pdx", type=Path)
    parser.add_argument("--measure", type=Path)
    parser.add_argument("--runs", type=int, default=8)
    parser.add_argument("--fishing", action="store_true", help="Validate the active fishing build")
    parser.add_argument("--check", type=Path)
    parser.add_argument("--limits", type=Path, default=HERE / "limits.json")
    args = parser.parse_args()
    if args.runs < 1:
        parser.error("runs must be positive")
    if args.check:
        data = json.loads(args.check.read_text())
    else:
        data = {"web": web(args.chrome, args.runs)}
        if args.sim:
            data["ios_sim"] = mobile("aarch64-apple-ios-sim",
                                     ["xcrun", "simctl", "spawn", args.sim], args.runs)
        for target, triple in [("android", "aarch64-linux-android"), ("ios", "aarch64-apple-ios")]:
            data[target] = mobile(triple, None, args.runs)
        if args.pdx and args.measure:
            data["playdate"] = playdate(args.pdx, args.measure)
        print(json.dumps(data, indent=2, sort_keys=True))
    limits = json.loads(args.limits.read_text())
    failures = check(data, limits, fishing=args.fishing)
    if failures:
        sys.exit("\n".join(failures))
