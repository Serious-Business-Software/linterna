"""Combine repeated crowd --profile runs without averaging scene identity or image hashes."""
import json
import statistics
import sys
from pathlib import Path


def read(path):
    rows = {}
    for line in Path(path).read_text().splitlines():
        row = json.loads(line)
        name = row["scene"]
        if name in rows:
            raise ValueError(f"duplicate scene {name}")
        rows[name] = row
    return rows


if __name__ == "__main__":
    runs = [read(p) for p in sys.argv[1:]]
    if not runs or not runs[0] or any(r.keys() != runs[0].keys() for r in runs):
        sys.exit("Pass one or more complete profiles with identical scene sets")
    for scene, row in runs[0].items():
        combined = {}
        for key in row:
            values = [r[scene][key] for r in runs]
            if key.endswith("_us") or key == "allocations":
                combined[key] = round(statistics.median(values), 3)
            elif any(v != values[0] for v in values):
                sys.exit(f"{scene} has inconsistent {key}")
            else:
                combined[key] = values[0]
        print(json.dumps(combined, separators=(",", ":")))
