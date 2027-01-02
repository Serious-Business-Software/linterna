"""Measure one package or a host fixture. Budgets are explicit integer ceilings."""
import argparse
import json
import os
from pathlib import Path
import re
import statistics
import subprocess
import sys
import tempfile
from zipfile import ZipFile


def package(path):
    if path.is_file():
        size = path.stat().st_size
        result = {"file_bytes": size}
        if path.suffix.lower() in {".ipa", ".apk", ".aab", ".zip"}:
            with ZipFile(path) as z:
                result["payload_bytes"] = sum(i.file_size for i in z.infolist())
        return result
    if not path.is_dir():
        raise ValueError(f"No package at {path}")
    files = {p.relative_to(path).as_posix(): p.stat().st_size
             for p in path.rglob("*") if not p.is_symlink() and p.is_file()}
    result = {"payload_bytes": sum(files.values())}
    if path.suffix.lower() == ".pdx":
        if not files.get("pdex.bin"):
            raise ValueError("Native Playdate build missing pdex.bin")
        simulator = sum(files.get(k, 0) for k in ("pdex.dylib", "pdex.so", "pdex.dll"))
        result.update(device_bytes=result["payload_bytes"] - simulator,
                      simulator_bytes=simulator, executable_bytes=files["pdex.bin"])
    return result


def emulator(text):
    result = {}
    for name in ("program", "heap", "stack"):
        numbers = re.findall(rf"^{name}: (\d+) bytes\b", text, re.M)
        if len(numbers) != 1:
            raise ValueError(f"Expected one {name} measurement")
        result[name + "_bytes"] = int(numbers[0])
    frames = re.findall(r"^all\s+(\d+) frames,", text, re.M)
    if len(frames) != 1 or not int(frames[0]):
        raise ValueError("Missing recording length")
    result["frames"] = int(frames[0])
    return result


def host(binary, runs):
    if sys.platform not in ("darwin", "linux") or runs < 1:
        raise ValueError("Host runs need macOS or Linux and a positive run count")
    peaks = []
    expected = None
    for _ in range(runs):
        with tempfile.TemporaryFile() as output:
            child = subprocess.Popen([str(binary.resolve())], stdout=output)
            _, status, usage = os.wait4(child.pid, 0)
            child.returncode = os.waitstatus_to_exitcode(status)
            if child.returncode:
                raise RuntimeError(f"Probe exit {child.returncode}")
            output.seek(0)
            sample = json.load(output)
            if expected is not None and expected != sample:
                raise ValueError("Probe output changed across runs")
            expected = sample
            peaks.append(usage.ru_maxrss * (1 if sys.platform == "darwin" else 1024))
    return dict(expected, rss_samples_bytes=peaks, peak_rss_bytes=max(peaks),
                median_peak_rss_bytes=statistics.median(peaks),
                host_binary_bytes=binary.stat().st_size)


def within(data, limits):
    return all(type(cap) is int and cap >= 0 and type(data.get(key)) in (int, float)
               and data[key] <= cap for key, cap in limits.items())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--package", type=Path)
    source.add_argument("--host", type=Path)
    parser.add_argument("--measure", type=Path, help="Playdate measure output")
    parser.add_argument("--runs", type=int, default=8)
    parser.add_argument("--limits", type=Path, help="JSON object of maximum values")
    args = parser.parse_args()
    data = host(args.host, args.runs) if args.host else package(args.package)
    if args.measure:
        if "device_bytes" not in data:
            parser.error("--measure requires a native .pdx directory")
        data.update(emulator(args.measure.read_text()))
    print(json.dumps(data, sort_keys=True))
    if args.limits and not within(data, json.loads(args.limits.read_text())):
        sys.exit("One or more footprint budgets exceeded or missing")
