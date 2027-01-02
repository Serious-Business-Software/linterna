"""Capture a connected Android probe or import instrumented hardware runs."""
import argparse
import json
import math
from pathlib import Path
import subprocess
import uuid

from bench import HERE, TARGET, check, summarize


def android(serial, runs):
    binary = TARGET / "aarch64-linux-android/release/target-profile"
    remote = "/data/local/tmp/linterna-" + uuid.uuid4().hex
    adb = ["adb", "-s", serial]
    if subprocess.check_output([*adb, "shell", "getprop", "ro.kernel.qemu"],
                               text=True, timeout=15).strip() == "1":
        raise ValueError("The hardware gate requires a physical device")
    subprocess.run([*adb, "push", str(binary), remote], stdout=subprocess.DEVNULL,
                   check=True, timeout=60)
    try:
        subprocess.run([*adb, "shell", "chmod", "700", remote], check=True, timeout=15)
        for _ in range(runs):
            row = json.loads(subprocess.check_output([*adb, "shell", remote], timeout=60))
            row["executable_bytes"] = binary.stat().st_size
            yield row
    finally:
        subprocess.run([*adb, "shell", "rm", "-f", remote], check=True, timeout=15)


def capture(target, samples, caps, energy_limit):
    if len(samples) < 8:
        raise ValueError("Supply at least eight runs")
    if any("energy_uj" in r or "metered_frames" in r for r in samples):
        if not all("energy_uj" in r and "metered_frames" in r for r in samples):
            raise ValueError("Incomplete energy measurements")
    for row in samples:
        for key in caps:
            value = row.get(key)
            if (type(value) not in (int, float) or not math.isfinite(value)
                    or value < 0 or (value == 0 and key != "allocations")):
                raise ValueError(f"Missing or invalid {key}")
        if "energy_uj" in row or energy_limit is not None:
            energy = row.get("energy_uj")
            frames = row.get("metered_frames")
            if type(energy) is not int or type(frames) is not int or min(energy, frames) <= 0:
                raise ValueError("Supply positive energy_uj and metered_frames from the same interval")
            row["frame_energy_uj"] = energy / frames
    if energy_limit is not None:
        caps = dict(caps, frame_energy_uj=energy_limit)
    # Meter totals can vary. Keep the raw observations but summarize their ratio.
    summary = summarize([{k: v for k, v in row.items() if k not in ("energy_uj", "metered_frames")}
                         for row in samples])
    summary["runs"] = samples
    result = {target: summary}
    return result, check(result, {target: caps})


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    budgets = json.loads((HERE / "hardware.json").read_text())
    parser.add_argument("target", choices=budgets)
    parser.add_argument("--label", required=True, help="Device model, OS and power mode")
    parser.add_argument("--max-uj", type=int)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--serial")
    source.add_argument("--jsonl", type=Path)
    args = parser.parse_args()
    if args.serial is not None:
        if args.target != "android_device" or args.max_uj is not None:
            parser.error("Use --serial only for unmetered Android runs")
        records = list(android(args.serial, 8))
    else:
        records = [json.loads(line) for line in args.jsonl.read_text().splitlines()]
    data, errors = capture(args.target, records, budgets[args.target], args.max_uj)
    data[args.target]["device"] = args.label
    print(json.dumps(data, indent=2))
    if errors:
        raise SystemExit("\n".join(errors))
