"""Conservative Cargo review leads. No dependency is automatically removed."""
from pathlib import Path
import re
import tomllib
import csv


def leads(manifest, source):
    features = manifest.get("features", {})
    active = set()
    pending = ["default"]
    while pending:
        feature = pending.pop()
        if feature in active:
            continue
        active.add(feature)
        pending.extend(features.get(feature, []))
    words = set(re.findall(r"\b\w+\b", source))
    deps = manifest.get("dependencies", {})
    enabled = []
    for key, dep in deps.items():
        if key.replace("-", "_") not in words:
            yield "unused-dependency", key, "No source token. Verify macro use, generated code and crate renaming."
        if isinstance(dep, dict) and dep.get("optional") and (
                key in active or "dep:" + key in active or any(x.startswith(key + "/") for x in active)):
            enabled.append(key)
    if len(enabled) >= 2:
        yield "default-fanout", ", ".join(sorted(enabled)), "Compare a minimal target feature set with the default build."
    for name in features.keys() - {"default"}:
        if name not in active and name not in words and not any(
                name in refs for refs in features.values()):
            yield "external-feature", name, "Check downstream callers and feature forwarding before removing an opt-in."


def scan(paths, dest):
    writer = csv.writer(dest)
    writer.writerow(["manifest", "rule", "subject", "review"])
    for name in paths:
        path = Path(name)
        if path.name != "Cargo.toml" or not name.startswith("crates/"):
            continue
        source = "\n".join(Path(p).read_text() for p in paths
                           if p.startswith(str(path.parent) + "/") and p.endswith(".rs"))
        for lead in sorted(leads(tomllib.loads(path.read_text()), source)):
            writer.writerow([name, *lead])
