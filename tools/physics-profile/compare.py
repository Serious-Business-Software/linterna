"""Compare two build directories, rotating the order for each pair."""
import argparse
import json
from pathlib import Path
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "target-profile"))
import bench


def run(folder, args):
    bench.TARGET = folder
    web = bench.web(args.chrome, 1, warmup=True)
    result = {"web": web["runs"][0], "gzip": web["metrics"]["gzip_bytes"]}
    for target in ["mac", "aarch64-apple-ios-sim", "aarch64-linux-android", "aarch64-apple-ios"]:
        binary = folder / target
        result[target + "_bytes"] = binary.stat().st_size
        if target == "mac":
            result["mac"] = json.loads(subprocess.check_output([binary]))
        elif target.endswith("-sim"):
            result["sim"] = json.loads(subprocess.check_output(
                ["xcrun", "simctl", "spawn", args.sim, binary]))
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("--sim", required=True)
    parser.add_argument("--chrome", default="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
    args = parser.parse_args()
    results = []
    for i in range(8):
        order = ["before", "after"]
        if i % 2:
            order.reverse()
        pair = {side: run(getattr(args, side).resolve(), args) for side in order}
        for target in ["mac", "web", "sim"]:
            for case, metrics in pair["before"][target].items():
                if isinstance(metrics, dict):
                    expected = results[0]["before"][target][case] if results else metrics
                    for side in order:
                        if pair[side][target][case]["state"] != expected["state"]:
                            raise ValueError(f"{target} {case} state mismatch")
        results.append(pair)
    print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
