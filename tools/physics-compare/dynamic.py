"""macOS release comparison. See README for the pack and probe builds."""

import csv
import hashlib
import itertools
import os
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile


def run(cmd):
    with tempfile.TemporaryFile() as f:
        proc = subprocess.Popen(cmd, stdout=f, stderr=f)
        _, status, usage = os.wait4(proc.pid, 0)
        proc.returncode = os.waitstatus_to_exitcode(status)
        f.seek(0)
        lines = f.read().decode().splitlines()
    if proc.returncode or any("ERROR" in line for line in lines):
        raise RuntimeError(lines[-10:])
    times = [int(line.split()[1]) / 1000 for line in lines if line.startswith("TIME ")]
    if len(times) != 150:
        raise ValueError(lines[:10])
    activity = int(
        next(line.split()[1] for line in lines if line.startswith(("PAIRS ", "ROWS ")))
    )
    return times, activity, usage.ru_maxrss


def digest(path, case):
    with tempfile.TemporaryFile() as f:
        subprocess.run([path, case, "--dump"], stdout=f, check=True)
        f.seek(0)
        return hashlib.file_digest(f, "sha256").hexdigest()


def compare(out, old, new, cases):
    exe = {"Before": old, "Godot": Path("godot").resolve()}
    if new != "-":
        exe["After"] = new
    with open(out, "w") as f:
        writer = csv.writer(f, lineterminator="\n")
        writer.writerow(
            [
                "case",
                "group",
                "order",
                "engine",
                "median_us",
                "mean_us",
                "p95_us",
                "p99_us",
                "max_us",
                "first_us",
                "rss_bytes",
                "binary_bytes",
                "min_pairs_or_rows",
            ]
        )
        for case in cases:
            if new != "-":
                h = digest(old, case)
                if h != digest(new, case):
                    raise ValueError("Snapshot or event divergence in " + case)
                print(case, h, flush=True)
            orders = list(itertools.permutations(exe))
            for i in range(8):
                order = (
                    orders[i % len(orders)] if i < 6 else orders[0 if i == 6 else -1]
                )
                for j, name in enumerate(order):
                    cmd = [exe[name]]
                    if name == "Godot":
                        cmd += [
                            "--headless",
                            "--fixed-fps",
                            "60",
                            "--quit-after",
                            "180",
                            "--",
                            "dynamic",
                        ]
                    ticks, activity, rss = run(cmd + [case])
                    if case in ("contacts", "slide") and activity < 1024:
                        raise ValueError((name, activity))
                    ts = sorted(ticks[30:])
                    writer.writerow(
                        [
                            case,
                            i + 1,
                            j + 1,
                            name,
                            round(statistics.median(ts), 4),
                            round(statistics.mean(ts), 4),
                            ts[113],
                            ts[118],
                            ts[-1],
                            ticks[0],
                            rss,
                            os.stat(cmd[0]).st_size,
                            activity,
                        ]
                    )
                    f.flush()


if __name__ == "__main__":
    compare(*sys.argv[1:4], sys.argv[4:] or ["contacts", "gravity", "rotate", "churn"])
