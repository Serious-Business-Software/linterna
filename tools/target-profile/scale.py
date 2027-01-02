"""Measure the highest tested one-bit draw count meeting all ceilings."""
import argparse
import json
import subprocess
from bench import TARGET, summarize, web

LEVELS = [128, 512, 2048, 8192]
CAPS = {"frame_p99_ns": 16666666, "live_bytes": 2097152, "allocations": 0}


def ladder(samples):
    if not samples or any([r["count"] for r in run] != LEVELS for run in samples):
        raise ValueError("Incomplete levels")
    levels = [summarize(list(rows)) for rows in zip(*samples)]
    highest = 0
    for level in levels:
        m = level["metrics"]
        if any(m[k] > v for k, v in CAPS.items()):
            break
        highest = m["count"]
    return dict(highest_passing=highest, levels=levels)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--chrome", default="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
    parser.add_argument("--sim", required=True)
    parser.add_argument("--runs", type=int, default=8)
    args = parser.parse_args()
    browser = ladder(web(args.chrome, args.runs, scale=True))
    sim = ladder([json.loads(subprocess.check_output([
        "xcrun", "simctl", "spawn", args.sim, str(TARGET / "scale/probe")], timeout=60))
        for _ in range(args.runs)])
    for a, b in zip(browser["levels"], sim["levels"]):
        if a["metrics"]["pixels"] != b["metrics"]["pixels"]:
            raise ValueError("Cross-target pixel divergence")
    print(json.dumps(dict(web=browser, ios_sim=sim, ceilings=CAPS), indent=2))
    if min(browser["highest_passing"], sim["highest_passing"]) < 2048:
        raise SystemExit("Draw capacity below 2048")
