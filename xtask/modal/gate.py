"""The Linterna merge gate on Modal (F-48).

`cargo xtask gate --remote` runs `modal run -q -w <result> xtask/modal/gate.py::main` with the payload on stdin:
one JSON header line (gate, parent and candidate shas, the gate flags, held-out scenarios by file name), then a git
bundle. The container runs the same gate (`xtask gate --local`) on the same commits and returns its rows and timings,
the candidate's smallest tuning scenario's hashes on Linux and a note on where it ran (see `remote::parse_result`).

Secrecy: held-out scenarios live only in memory, the function input and a tmpfs directory deleted before returning.
They are never written to the Volume and never printed; logs carry labels only.

Cache: the Volume holds tarballs keyed by the Cargo.lock hash and toolchain, one per profile, of registry dependency
artifacts only. Workspace crates are stripped before saving, and every checkout is made before its cache is
unpacked (sources newer than any artifact), so a parent and a candidate can never share or reuse each other's code.
"""

import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

import modal

RUST = "1.95.0"
CARGO_DENY = "0.19.6"
WASM_BINDGEN = os.environ.get("LINTERNA_WASM_BINDGEN") or "0.2.130"
MUSL = "x86_64-unknown-linux-musl"
RELEASES = "https://github.com"

image = (
    modal.Image.debian_slim(python_version="3.13")
    .apt_install("git", "curl", "ca-certificates", "build-essential", "pkg-config", "mesa-vulkan-drivers", "libvulkan1")
    .run_commands(
        f"curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain {RUST}"
        " -c rustfmt -c clippy -t wasm32-unknown-unknown",
        f"curl -sSfL {RELEASES}/EmbarkStudios/cargo-deny/releases/download/{CARGO_DENY}/cargo-deny-{CARGO_DENY}-{MUSL}.tar.gz"
        f" | tar -xz -C /tmp && mv /tmp/cargo-deny-{CARGO_DENY}-{MUSL}/cargo-deny /root/.cargo/bin/",
        f"curl -sSfL {RELEASES}/wasm-bindgen/wasm-bindgen/releases/download/{WASM_BINDGEN}/wasm-bindgen-{WASM_BINDGEN}-{MUSL}.tar.gz"
        f" | tar -xz -C /tmp && mv /tmp/wasm-bindgen-{WASM_BINDGEN}-{MUSL}/wasm-bindgen /root/.cargo/bin/",
    )
    .env({"PATH": "/root/.cargo/bin:/usr/local/bin:/usr/bin:/bin", "RUSTUP_HOME": "/root/.rustup"})
)
app = modal.App("linterna-judge")
cache = modal.Volume.from_name("linterna-judge-cache", create_if_missing=True)

SHA = re.compile(r"^[0-9a-f]{40}$")
NAME = re.compile(r"^[a-z0-9][a-z0-9_-]*\.json$")
WORK, CACHE, CORPUS = Path("/work"), Path("/cache"), Path("/dev/shm/corpus")


def log(message):
    print(f"remote: {message}", flush=True)


def run(*cmd, cwd=None, env=None):
    done = subprocess.run(cmd, cwd=cwd, env=env, capture_output=True, text=True)
    if done.returncode != 0:
        tail = "\n".join(done.stderr.splitlines()[-15:])
        raise RuntimeError(f"`{' '.join(cmd[:4])}` failed ({done.returncode}): {tail}")
    return done.stdout


def key(repo, sha):
    lock = subprocess.run(["git", "show", f"{sha}:Cargo.lock"], cwd=repo, capture_output=True, check=True).stdout
    return f"{hashlib.sha256(lock).hexdigest()[:16]}-{RUST}"


def restore(name, dest):
    tar = CACHE / name
    if not tar.is_file():
        return False
    dest.mkdir(parents=True, exist_ok=True)
    run("tar", "-xf", str(tar), "-C", str(dest))
    return True


def strip(target, members):
    """Removes every workspace-crate artifact under `target` (any profile dir, found by its `deps`)."""
    for profile in [p.parent for p in target.rglob("deps") if p.is_dir()]:
        for gone in ("incremental", "examples"):
            shutil.rmtree(profile / gone, ignore_errors=True)
        for f in profile.iterdir():
            if f.is_file() or f.is_symlink():
                f.unlink()
        for sub in ("deps", ".fingerprint", "build"):
            for f in list((profile / sub).glob("*")):
                if f.name.removeprefix("lib").rsplit("-", 1)[0] in members:
                    shutil.rmtree(f) if f.is_dir() and not f.is_symlink() else f.unlink()


def save(name, src):
    tar = CACHE / name
    if tar.exists() or not src.is_dir():
        return False
    tmp = CACHE / f".{name}.{os.getpid()}-{time.time_ns()}"
    run("tar", "-cf", str(tmp), "-C", str(src), ".")
    os.replace(tmp, tar)  # Whole tarballs only: concurrent gates write identical content, the last rename wins.
    return True


def members(checkout):
    meta = json.loads(run("cargo", "metadata", "--no-deps", "--format-version", "1", "--offline", cwd=checkout))
    names = {p["name"] for p in meta["packages"]} | {t["name"] for p in meta["packages"] for t in p["targets"]}
    return names | {n.replace("-", "_") for n in names}


def checkout(repo, sha):
    path = repo / ".worktrees" / f"gate-{sha[:12]}"
    if not path.exists():
        run("git", "worktree", "add", "-f", "--detach", str(path), sha, cwd=repo)
    return path


def gate_in_container(header, bundle):
    started = time.time()
    head = json.loads(header)
    shas = [head["gate"], head["parent"], head["candidate"]]
    if not all(SHA.match(s) for s in shas) or not all(isinstance(a, str) for a in head["args"]):
        raise ValueError("bad header")
    gate_sha, parent, candidate = shas
    repo, home = WORK / "repo", WORK / "cargo-home"
    repo.mkdir(parents=True)
    (WORK / "in.bundle").write_bytes(bundle)
    run("git", "init", "-q", cwd=repo)
    run("git", "fetch", "-q", str(WORK / "in.bundle"), "refs/*:refs/*", cwd=repo)
    run("git", "checkout", "-q", "--detach", gate_sha, cwd=repo)
    held = CORPUS / "held-out"
    held.mkdir(parents=True, mode=0o700)
    for name, text in head["held_out"].items():
        if not NAME.match(name):
            raise ValueError("bad held-out file name")
        (held / name).write_text(text)
    log(f"commits fetched, {len(head['held_out'])} held-out scenario(s) in tmpfs")
    pk, ck, gk = key(repo, parent), key(repo, candidate), key(repo, gate_sha)
    pw, cw = checkout(repo, parent), checkout(repo, candidate)
    hits = [restore(f"registry-{ck}.tar", home)]
    for k, dest, profiles in [
        (gk, repo / "target", ["debug"]),
        (pk, pw / "target", ["debug"]),
        (ck, cw / "target", ["debug", "release", "wasm32-unknown-unknown"]),
        (ck, cw / "target" / "answer", ["debug", "wasm32-unknown-unknown"]),
    ]:
        hits += [restore(f"deps-{k}-{p}.tar", dest / p) for p in profiles]
    log(f"cache {sum(hits)}/{len(hits)} hit(s) for {ck}")
    env = dict(os.environ, CARGO_HOME=str(home), ENGINE_CORPUS=str(CORPUS))
    run("cargo", "build", "-q", "-p", "xtask", cwd=repo, env=env)
    xtask, result = str(repo / "target/debug/xtask"), WORK / "gate.json"
    xp_args = [xtask, "xp-hashes", "--candidate", candidate] + (["--full"] if "--full" in head["args"] else [])
    xp = subprocess.Popen(xp_args, cwd=repo, env=env, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    args = ["gate", "--local", "--parent", parent, "--candidate", candidate, *head["args"], "--emit-json", str(result)]
    gate = subprocess.Popen([xtask, *args], cwd=repo, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    for line in gate.stdout:
        print(line, end="", flush=True)  # The gate's own rows: held-out details are withheld by the gate itself.
    code, (xp_out, _) = gate.wait(), xp.communicate()
    if not result.is_file():
        raise RuntimeError(f"the container gate exited {code} without a result")
    emitted = json.loads(result.read_text())
    lines = [l for l in xp_out.splitlines() if l.startswith("{")]
    xp_result = json.loads(lines[-1]) if lines else {"error": "the Linux hash run printed nothing"}
    names = members(cw)
    saved = [save(f"registry-{ck}.tar", home)]
    for profile in ["debug", "release", "wasm32-unknown-unknown"]:
        if not (CACHE / f"deps-{ck}-{profile}.tar").exists() and (cw / "target" / profile).is_dir():
            strip(cw / "target" / profile, names)
            saved.append(save(f"deps-{ck}-{profile}.tar", cw / "target" / profile))
    if any(saved):
        cache.commit()
    rustc = run("rustc", "--version", cwd=cw, env=env).strip()
    info = (
        f"Modal linterna-judge, {os.cpu_count()} CPUs, {rustc}, Linux x86_64, CARGO_TARGET_DIR <checkout>/target per"
        f" checkout (answer key <candidate>/target/answer), deps cache {ck} {sum(hits)}/{len(hits)} hit(s),"
        f" container {time.time() - started:.0f} s"
    )
    return json.dumps({**emitted, "xp": xp_result, "info": info})


@app.function(image=image, cpu=16.0, memory=32768, timeout=1800, volumes={"/cache": cache})
def gate(header: str, bundle: bytes) -> str:
    try:
        return gate_in_container(header, bundle)
    except Exception as e:  # Every failure becomes a result the gate fails closed on.
        return json.dumps({"error": f"{type(e).__name__}: {e}"})
    finally:
        shutil.rmtree(CORPUS, ignore_errors=True)


@app.local_entrypoint()
def main():
    data = sys.stdin.buffer.read()
    header, _, bundle = data.partition(b"\n")
    return gate.remote(header.decode(), bundle)
