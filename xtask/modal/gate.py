"""The Linterna merge gate on Modal (F-48).

`cargo xtask gate --remote` runs `modal run -q -w <result> <the judge's xtask/modal/gate.py>::main` with the
payload on stdin: one JSON header line (gate, parent and candidate shas, the gate flags, held-out scenarios by file
name), then a git bundle. The gate sha is the judge's: the merge-base with the canonical horde-foundation tip (read with git ls-remote), whose
xtask passed the gate and was pushed. The container returns the judge's rows and timings, the candidate's smallest tuning scenario's hashes on Linux and a note
on where it ran (see `remote::parse_result`).

Integrity: the judge (the merge-base of the candidate and the canonical horde-foundation tip, no older than GATE_EPOCH, chosen locally) is exported and
built by root before any candidate code exists in a build.
It runs as root with `ENGINE_GATE_CHILD_UID/GID`, so every child it starts (git, cargo, tests, the candidate's
binaries) runs as the unprivileged `gate` user, which cannot write the judge, its result and report directory, the judge's
registry or the cache (root-only; the function fails if the gate user could write it). The judge writes nothing into
a directory the gate user can write: red_green's copies run as the gate user, and every `gate` process is killed
before each check, before the report, after the judge exits and before root deletes anything. The judge's exit
status must agree with its verdict. Only the held-out determinism runs (as the `heldout` user) can read the
held-out scenarios, and nothing that leaves the container quotes a process that could: the Linux hashes run before
the scenarios exist, every error is a fixed label with an exit code, and the gate reduces held-out failures to a tick
and a label.

Secrecy: held-out scenarios live only in memory, the function input and a tmpfs directory deleted before returning.
They are never written to the Volume and never printed; logs carry labels only.

Cache: the Volume holds the cargo registry, keyed by the candidate's Cargo.lock hash and the toolchain, and one
third-party dependency cache per trusted judge lock, keyed by the judge's Cargo.lock text, the rustc version and
the builder version. Both are written by root before any candidate code runs. The dependency cache is built from
the judge workspace only, then `cargo clean --workspace` removes every workspace package: a seeded checkout still
compiles all of its own code, while the unmodified third-party artifacts are reused. The cache directory and every
entry are read-only to the gate user (the judge process reads it as root and copies a writable seed into each
checkout); a candidate whose Cargo.lock differs from the judge's never gets the cache. The registry is keyed by the
candidate's lock because that is what the candidate fetches; neither cache ever holds candidate build output.
"""

import hashlib
import json
import os
import re
import shutil
import stat
import subprocess
import sys
import time
from pathlib import Path

import modal

RUST = "1.95.0"
DEP_BUILDER = "f81-1"  # Must equal xtask::gate::dep_cache::BUILDER.
CARGO_DENY = "0.19.6"
WASM_BINDGEN = os.environ.get("LINTERNA_WASM_BINDGEN") or "0.2.130"
# The version reaches root shell commands in the image build below: digits and dots only, or refuse to build.
if not re.fullmatch(r"\d+\.\d+\.\d+", WASM_BINDGEN):
    sys.exit(f"refusing the wasm-bindgen version {WASM_BINDGEN!r}: it must look like 0.2.130")
MUSL = "x86_64-unknown-linux-musl"
RELEASES = "https://github.com"
UID = 1000  # The unprivileged `gate` user every candidate process runs as.
HELD = 1001  # The only user that can read the held-out scenarios: the held-out determinism runs.

image = (
    modal.Image.debian_slim(python_version="3.13")
    .apt_install("git", "curl", "ca-certificates", "build-essential", "pkg-config", "mesa-vulkan-drivers", "libvulkan1", "libasound2-dev", "libudev-dev")
    .run_commands(
        f"useradd -m -u {UID} -U gate",
        f"useradd -M -u {HELD} -U heldout",
        f"curl -sSf https://sh.rustup.rs | RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo sh -s -- -y --no-modify-path"
        f" --profile minimal --default-toolchain {RUST} -c rustfmt -c clippy -t wasm32-unknown-unknown",
        f"curl -sSfL {RELEASES}/EmbarkStudios/cargo-deny/releases/download/{CARGO_DENY}/cargo-deny-{CARGO_DENY}-{MUSL}.tar.gz"
        f" | tar -xz -C /tmp && mv /tmp/cargo-deny-{CARGO_DENY}-{MUSL}/cargo-deny /opt/cargo/bin/",
        f"curl -sSfL {RELEASES}/wasm-bindgen/wasm-bindgen/releases/download/{WASM_BINDGEN}/wasm-bindgen-{WASM_BINDGEN}-{MUSL}.tar.gz"
        f" | tar -xz -C /tmp && mv /tmp/wasm-bindgen-{WASM_BINDGEN}-{MUSL}/wasm-bindgen /opt/cargo/bin/",
        "chmod -R a+rX,go-w /opt/rustup /opt/cargo",
    )
    .env({"PATH": "/opt/cargo/bin:/usr/local/bin:/usr/bin:/bin", "RUSTUP_HOME": "/opt/rustup"})
)
app = modal.App("linterna-judge")
cache = modal.Volume.from_name("linterna-judge-cache", create_if_missing=True)

SHA = re.compile(r"^[0-9a-f]{40}$")
NAME = re.compile(r"^[a-z0-9][a-z0-9_-]*\.json$")
WORK, CACHE, SHM_ROOT = Path("/work"), Path("/cache"), Path("/dev/shm/linterna-root")
CORPUS = SHM_ROOT / "corpus"  # Root-owned parent (0711: no listing, no writing) made before any gate-user code.
AS_GATE = {"user": UID, "group": UID, "extra_groups": []}


def log(message):
    print(f"remote: {message}", flush=True)


def run(*cmd, cwd=None, env=None, gate=False, stdout=None):
    who = AS_GATE if gate else {}
    done = subprocess.run(cmd, cwd=cwd, env=env, capture_output=stdout is None, stdout=stdout, text=stdout is None, **who)
    if done.returncode != 0:  # A fixed message: no output of a failed step ever leaves the container.
        raise RuntimeError(f"{os.path.basename(str(cmd[0]))} {cmd[1] if len(cmd) > 1 else ''} failed (exit {done.returncode})")
    return done.stdout


def verdict_agrees(code, emitted):
    """The judge's exit status must match its rows: 0 exactly when no row failed. Anything else fails closed."""
    rows = emitted.get("rows")
    if not isinstance(rows, list) or not rows:
        return False
    failed = any(isinstance(r, list) and len(r) > 1 and r[1] == "FAIL" for r in rows)
    return code == (1 if failed else 0)


def private_path(path, mode, owner=None, data=None):
    """Creates `path` (a directory, or a file with `data`) that must not exist yet, checks with lstat that it is a
    real directory or file owned by root, then sets its mode and owner without following symlinks."""
    if data is None:
        os.mkdir(path, mode)  # Raises if anything, a planted symlink included, is already there.
    else:
        fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, mode)
        with os.fdopen(fd, "w") as f:
            f.write(data)
    st = os.lstat(path)
    kind = stat.S_ISDIR(st.st_mode) if data is None else stat.S_ISREG(st.st_mode)
    if not kind or st.st_uid != os.getuid():
        raise RuntimeError("a private path is not what was just created")
    os.chmod(path, mode)  # A real directory or file just made in a parent only root can write.
    if owner is not None:
        os.lchown(path, owner, owner)


def wipe_shared_tmp(uids):
    """Removes /tmp and /dev/shm entries owned by the unprivileged users (symlinks themselves, never targets)."""
    for base in (Path("/tmp"), Path("/dev/shm")):
        for entry in base.iterdir():
            st = os.lstat(entry)
            if st.st_uid in uids:
                shutil.rmtree(entry) if stat.S_ISDIR(st.st_mode) else entry.unlink()


def kill_user(uid):
    """SIGKILLs every process owned by `uid` (by scanning /proc, never by name), until none is left."""
    for _ in range(50):
        pids = []
        for status in Path("/proc").glob("[0-9]*/status"):
            try:
                fields = dict(l.split(":", 1) for l in status.read_text().splitlines() if ":" in l)
            except OSError:
                continue
            if str(uid) in fields.get("Uid", "").split():  # Real, effective, saved or filesystem uid.
                pids.append(int(status.parent.name))
        if not pids:
            return
        for pid in pids:
            try:
                os.kill(pid, 9)
            except ProcessLookupError:
                pass
        time.sleep(0.1)
    raise RuntimeError(f"processes of uid {uid} survived SIGKILL")


def dep_key(lock, rustc):
    """The same FNV-1a key as `xtask::gate::dep_cache::key`: lock, rustc and builder, NUL separated."""
    data = (lock + "\0" + rustc + "\0" + DEP_BUILDER).encode()
    value = 0xCBF29CE484222325
    for byte in data:
        value = ((value ^ byte) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return f"{value:016x}"


def writable_by_gate(path):
    """Whether any entry under `path` is writable by the gate user (the cache must not be)."""
    def owned(entry):
        st = os.lstat(entry)
        mode = st.st_mode
        return (
            st.st_uid == UID
            or (st.st_gid == UID and mode & 0o020)
            or (mode & 0o002)
        )
    for root, dirs, files in os.walk(path, followlinks=False):
        for name in [root, *(os.path.join(root, n) for n in dirs + files)]:
            if os.path.islink(name) or owned(name):
                return True
    return False


def dependency_cache(judge, renv, lock):
    """Builds (or finds) the read-only third-party cache for the judge's lock; returns (path, hit).

    Every cargo command runs as root in the judge tree, never on candidate code. `cargo clean --workspace` keeps the
    third-party artifacts and removes every judge workspace artifact, so a seeded candidate target still has to
    compile its own workspace crates.
    """
    rustc = run("rustc", "--version", cwd=judge, env=renv).strip()
    key = dep_key(lock, rustc)
    final = CACHE / f"deps-{key}"
    if (final / "READY").is_file():
        log(f"dependency cache hit for {key}")
        return final, True
    sweep_stale_dep_builds()
    build = WORK / "depbuild"
    shutil.rmtree(build, ignore_errors=True)
    target = build / "target"
    target.mkdir(parents=True)
    env = dict(renv, CARGO_TARGET_DIR=str(target))
    run("cargo", "test", "-q", "--workspace", "--no-run", cwd=judge, env=env)
    run("cargo", "test", "-q", "--workspace", "--release", "--no-run", cwd=judge, env=env)
    run("cargo", "clippy", "-q", "--workspace", "--all-targets", "--", "-D", "warnings", cwd=judge, env=env)
    run("cargo", "clean", "-q", "--workspace", cwd=judge, env=env)
    # `--workspace` alone cleans only the dev profile; the release workspace builds must go too (F-81).
    run("cargo", "clean", "-q", "--workspace", "--release", cwd=judge, env=env)
    tmp = CACHE / f".deps-{key}.{os.getpid()}-{time.time_ns()}"
    tmp.mkdir(mode=0o755)
    try:
        return publish_dep_cache(tmp, final, target, build, key, lock, rustc)
    except BaseException:
        # A failed publish must not leave a half-built copy on the Volume.
        shutil.rmtree(tmp, ignore_errors=True)
        cache.commit()
        raise


def prune_dep_caches(keep):
    """Keeps only the `keep` newest published caches: the Volume allows 500,000 files and each cache holds tens of
    thousands. A gate still reading a pruned cache fails closed and is simply re-run."""
    published = sorted(CACHE.glob("deps-*/READY"), key=lambda ready: ready.stat().st_mtime, reverse=True)
    for ready in published[keep:]:
        old = ready.parent
        run("chmod", "-R", "u+w", str(old))
        shutil.rmtree(old, ignore_errors=True)


def sweep_stale_dep_builds():
    """Removes temporary cache copies that a killed or failed container left on the Volume over an hour ago."""
    cutoff = time.time() - 3600
    for stale in CACHE.glob(".deps-*"):
        try:
            if stale.stat().st_mtime < cutoff:
                shutil.rmtree(stale, ignore_errors=True)
        except OSError:
            pass


def publish_dep_cache(tmp, final, target, build, key, lock, rustc):
    """Copies the built third-party target into `tmp` on the Volume, seals it read-only and renames it to `final`."""
    # /work is the container's disk and /cache is the Volume, so a rename here fails with EXDEV: copy across.
    # The Volume refuses hard links (cargo hard-links its outputs), so `cp -a` fails; copy files apart instead,
    # keeping modes and timestamps (cargo's freshness checks read mtimes).
    (tmp / "target").mkdir(mode=0o755)
    run("cp", "-R", "--preserve=mode,timestamps", f"{target}/.", str(tmp / "target"))
    for name, text in [("Cargo.lock", lock), ("rustc-version", rustc), ("builder", DEP_BUILDER), ("READY", "ready\n")]:
        (tmp / name).write_text(text)
        os.chmod(tmp / name, 0o444)
    run("chmod", "-R", "a-w", str(tmp))
    if writable_by_gate(tmp):
        shutil.rmtree(tmp, ignore_errors=True)
        raise RuntimeError("the dependency cache is writable by the gate user")
    if (final / "READY").is_file():  # Another container published the same key while this one built it.
        shutil.rmtree(tmp, ignore_errors=True)
        return final, True
    try:
        os.rename(tmp, final)
    except OSError:
        if (final / "READY").is_file():
            shutil.rmtree(tmp, ignore_errors=True)
            return final, True
        raise
    shutil.rmtree(build, ignore_errors=True)
    prune_dep_caches(keep=3)
    cache.commit()
    log(f"dependency cache saved for {key}")
    return final, False


def seed_judge_target(dep, judge):
    """Copies the read-only cache into the judge's own target; root makes its copy writable."""
    target = judge / "target"
    shutil.rmtree(target, ignore_errors=True)
    target.mkdir(parents=True)
    run("cp", "-a", f"{dep}/target/.", str(target))
    run("chmod", "-R", "u+w", str(target))


def gate_in_container(header, bundle):
    started = time.time()
    head = json.loads(header)
    shas = [head["gate"], head["parent"], head["candidate"]]
    if not all(SHA.match(s) for s in shas) or not all(isinstance(a, str) for a in head["args"]):
        raise ValueError("bad header")
    gate_sha, parent, candidate = shas
    private_path(SHM_ROOT, 0o711)  # Before any gate-user code: nothing can be planted at the corpus path.
    private_path(CORPUS, 0o700)
    repo, home, judge, out = WORK / "repo", WORK / "home", WORK / "judge", WORK / "out"
    judge_home, cargo_home, root_home = WORK / "judge-cargo", home / "cargo", WORK / "root-home"
    for d, mode in [(WORK, 0o755), (out, 0o700), (judge, 0o755), (judge_home, 0o700), (root_home, 0o711), (CACHE, 0o700)]:
        d.mkdir(mode=mode, parents=True, exist_ok=True)
        os.chmod(d, mode)
    for d in [home, repo, cargo_home]:
        d.mkdir(parents=True, exist_ok=True)
        os.chown(d, UID, UID)
    if subprocess.run(["test", "-w", str(CACHE)], **AS_GATE).returncode == 0:
        raise RuntimeError("the cache is writable by the gate user")
    (WORK / "in.bundle").write_bytes(bundle)
    os.chmod(WORK / "in.bundle", 0o644)
    genv = dict(os.environ, HOME=str(home), GIT_NO_REPLACE_OBJECTS="1", GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL="/dev/null")
    run("git", "init", "-q", cwd=repo, env=genv, gate=True)
    run("git", "fetch", "-q", str(WORK / "in.bundle"), "refs/*:refs/*", cwd=repo, env=genv, gate=True)
    run("git", "checkout", "-q", "--detach", parent, cwd=repo, env=genv, gate=True)
    run("sh", "-c", "echo /.worktrees/ >> .git/info/exclude", cwd=repo, gate=True)
    trees = lambda: run("git", "rev-parse", f"{parent}^{{tree}}", f"{candidate}^{{tree}}", cwd=repo, env=genv, gate=True)
    pinned = trees()
    with open(WORK / "judge.tar", "wb") as tar:
        run("git", "archive", gate_sha, cwd=repo, env=genv, gate=True, stdout=tar)
    run("tar", "-xf", str(WORK / "judge.tar"), "-C", str(judge))
    if not all(NAME.match(name) for name in head["held_out"]):
        raise ValueError("bad held-out file name")
    log(f"commits fetched, judge {gate_sha[:12]}")
    lock = run("git", "show", f"{candidate}:Cargo.lock", cwd=repo, env=genv, gate=True)
    judge_lock = (judge / "Cargo.lock").read_text()
    key = f"{hashlib.sha256(lock.encode()).hexdigest()[:16]}-{RUST}"
    registry = CACHE / f"registry-{key}.tar"
    hit = registry.is_file()
    if hit:
        run("tar", "-xf", str(registry), "-C", str(judge_home))
    renv = dict(os.environ, HOME=str(WORK), CARGO_HOME=str(judge_home), CARGO_TARGET_DIR=str(judge / "target"))
    dep, dep_hit = dependency_cache(judge, renv, judge_lock)
    cand_lock = WORK / "fetch"
    cand_lock.mkdir(exist_ok=True)
    with open(WORK / "cand.tar", "wb") as tar:
        run("git", "archive", candidate, "Cargo.toml", "Cargo.lock", "crates", "xtask", cwd=repo, env=genv, gate=True, stdout=tar)
    run("tar", "-xf", str(WORK / "cand.tar"), "-C", str(cand_lock))
    run("cargo", "fetch", "-q", cwd=cand_lock, env=renv)
    if not hit:  # Saved by root before any candidate code has run.
        tmp = CACHE / f".registry-{key}.{os.getpid()}-{time.time_ns()}"
        run("tar", "-cf", str(tmp), "-C", str(judge_home), "registry", "git") if (judge_home / "git").exists() else run(
            "tar", "-cf", str(tmp), "-C", str(judge_home), "registry"
        )
        os.replace(tmp, registry)
        cache.commit()
    run("cp", "-a", str(judge_home / "registry"), str(cargo_home))
    run("chown", "-R", f"{UID}:{UID}", str(cargo_home))
    seed_judge_target(dep, judge)
    run("cargo", "build", "-q", "-p", "xtask", cwd=judge, env=renv)
    log(f"judge built, registry cache {'hit' if hit else 'saved'} for {key}, dependency cache {'hit' if dep_hit else 'saved'}")
    xtask, result = str(judge / "target/debug/xtask"), out / "gate.json"
    env = dict(os.environ, HOME=str(home), CARGO_HOME=str(cargo_home), ENGINE_CORPUS=str(CORPUS))
    # The Linux hashes run to completion before the held-out scenarios exist in the container.
    xp_args = [xtask, "xp-hashes", "--candidate", candidate] + (["--full"] if "--full" in head["args"] else [])
    xp = subprocess.run(xp_args, cwd=repo, env=env, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, **AS_GATE)
    kill_user(UID)
    lines = [l for l in xp.stdout.splitlines() if l.startswith("{")]
    xp_result = json.loads(lines[-1]) if lines else {"error": f"xp runner failed (exit {xp.returncode})"}
    log("Linux hashes done")
    held = CORPUS / "held-out"
    private_path(held, 0o700, HELD)
    for name, text in head["held_out"].items():
        private_path(held / name, 0o600, HELD, text)
    os.lchown(CORPUS, HELD, HELD)
    log(f"{len(head['held_out'])} held-out scenario(s) in tmpfs")
    args = ["gate", "--local", "--parent", parent, "--candidate", candidate, *head["args"]]
    args += ["--emit-json", str(result), "--report-dir", str(out)]
    # The judge's own HOME is root's and not writable by the gate user (it holds the gate lock file).
    child = dict(env, HOME=str(root_home), ENGINE_GATE_CHILD_UID=str(UID), ENGINE_GATE_CHILD_GID=str(UID))
    child.update(ENGINE_GATE_HELD_UID=str(HELD), ENGINE_GATE_HELD_GID=str(HELD), ENGINE_GATE_CHILD_HOME=str(home))
    dep_note = "judge lock only"
    if lock == judge_lock:
        child["ENGINE_GATE_DEP_CACHE"] = str(dep)
        dep_note = f"dependency cache {'hit' if dep_hit else 'saved'}"
    gate = subprocess.Popen(
        [xtask, *args], cwd=repo, env=child, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, start_new_session=True
    )
    for line in gate.stdout:
        print(line, end="", flush=True)  # The judge's own rows: held-out details are withheld by the gate itself.
    code = gate.wait()
    kill_user(UID)
    kill_user(HELD)
    if not result.is_file():
        raise RuntimeError(f"the judge exited {code} without a result")
    emitted = json.loads(result.read_text())
    if trees() != pinned:
        raise RuntimeError("the parent's or candidate's tree changed during the gate")
    if not verdict_agrees(code, emitted):
        raise RuntimeError(f"the judge exited {code}, which disagrees with its rows")
    rustc = run("rustc", "--version", cwd=judge, env=renv).strip()
    info = (
        f"Modal linterna-judge, {os.cpu_count()} CPUs, {rustc}, Linux x86_64, candidate code as uid {UID},"
        f" CARGO_TARGET_DIR <checkout>/target per checkout (tests and answer key share <candidate>/target),"
        f" registry cache {key} {'hit' if hit else 'miss'}, {dep_note}, container {time.time() - started:.0f} s"
    )
    return json.dumps({**emitted, "xp": xp_result, "info": info})


# retries=0 and a short startup_timeout: a container that cannot start fails the gate once, never in a loop.
@app.function(
    image=image, cpu=16.0, memory=32768, timeout=3600, volumes={"/cache": cache}, retries=0, startup_timeout=300
)
def gate(header: str, bundle: bytes) -> str:
    try:
        return gate_in_container(header, bundle)
    except Exception as e:  # Every failure becomes a result the gate fails closed on.
        return json.dumps({"error": f"{type(e).__name__} {e}"})  # The local side keeps only its label.
    finally:
        kill_user(UID)  # Before root deletes anything the gate user could write.
        kill_user(HELD)
        wipe_shared_tmp({UID, HELD})
        shutil.rmtree(SHM_ROOT, ignore_errors=True)


@app.local_entrypoint()
def main():
    data = sys.stdin.buffer.read()
    header, _, bundle = data.partition(b"\n")
    return gate.remote(header.decode(), bundle)
