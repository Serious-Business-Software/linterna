"""Cross-check the performance lint inventory against the Git index, from the repo root."""
import csv
import html
import json
import re
import subprocess
from collections import Counter, defaultdict
from pathlib import Path
from manifests import scan

OUT = Path("target/perf-coverage")
OUT.mkdir(parents=True, exist_ok=True)
DOC = Path("docs/performance")
paths = sorted(subprocess.check_output(["git", "ls-files", "-z"]).decode().split("\0")[:-1])
with (OUT / "manifests.csv").open("w") as manifest_report:
    scan(paths, manifest_report)
native = [p for p in paths if p.endswith((".rs", ".wgsl"))]
inventory = OUT / "inventory.jsonl"
with (OUT / "findings.jsonl").open("wb") as dest:
    subprocess.run(["tools/perf-lint/target/release/perf-lint", "--jsonl",
                    f"--inventory={inventory}", *native], stdout=dest, check=True)
hits = defaultdict(list)
with (OUT / "findings.jsonl").open() as src:
    for row in map(json.loads, src):
        hits[row["path"]].append(row)
with inventory.open() as src:
    scanned = {r["path"]: r for r in map(json.loads, src)}
if set(native) != set(scanned) or any(r["error"] for r in scanned.values()):
    raise SystemExit("Incomplete source inventory")

# These are lexical review prompts only. Keep them separate from AST scores.
glue = {".py", ".js", ".ts", ".swift", ".kt", ".wat", ".html", ".tmpl", ".sym"}
patterns = {
    "synchronous IO": r"\b(?:readFileSync|writeFileSync|readBytes|read_text|write_text|localStorage|runBlocking)\b",
    "serialization": r"\b(?:JSON\.(?:parse|stringify)|json\.(?:loads|dumps)|JSONEncoder|JSONDecoder)\b",
    "loop": r"\b(?:for|while|forEach|map|filter|reduce)\b",
    "synchronization": r"\b(?:synchronized|await|join|sleep|sync|wait)\b",
    "copy or construction": r"\b(?:new |copyOf|clone\(|slice\(|toList\(|Array\()",
}
decl = re.compile(r"\b(?:func|function|fun|def|class|interface|protocol|fn|enum|struct)\s+([\w$]+)")
totals = defaultdict(Counter)
methods = {"function", "method", "trait method", "foreign function"}
counts = Counter()
with (OUT / "files.csv").open("w") as ff, (OUT / "interfaces.csv").open("w") as fi, (OUT / "platform.csv").open("w") as fp:
    files, api, other = map(csv.writer, (ff, fi, fp))
    files.writerow(["path", "analysis", "declarations", "candidates", "top score"])
    api.writerow(["path", "line", "scope", "kind", "name", "visibility", "has body", "candidates in span"])
    other.writerow(["path", "line", "review prompt"])
    for p in paths:
        path = Path(p)
        area = path.parts[1] if p.startswith("crates/") else path.parts[0]
        stats = totals[area]
        items = []
        if p in scanned:
            mode = "Rust" if p.endswith(".rs") else "WGSL"
            items = scanned[p]["items"]
        elif path.suffix in glue:
            mode = "lexical"
        else:
            files.writerow([p, "outside source rules", "", "", ""])
            counts["other"] += 1
            continue
        if mode in ("lexical", "WGSL"):
            for n, line in enumerate(path.read_text().splitlines(), 1):
                for name in decl.findall(line):
                    items.append(dict(name=name, line=n, kind="lexical declaration"))
                if mode == "lexical":
                    for rule, pattern in patterns.items():
                        if re.search(pattern, line):
                            other.writerow([p, n, rule])
                            stats["prompts"] += 1
        for item in items:
            kind = item["kind"]
            counts[kind] += 1
            stats["routines"] += int(kind in methods)
            span_hits = sum(item["line"] <= r["line"] <= item["end"] for r in hits[p]) if item.get("body") else ""
            api.writerow([p, item["line"], item.get("scope"), kind, item["name"],
                          item.get("visibility"), item.get("body"), span_hits])
        score = max((r["score"] for r in hits[p]), default=0)
        files.writerow([p, mode, len(items), len(hits[p]), score])
        stats[mode] += 1
        stats["leads"] += len(hits[p])
        stats["score"] = max(score, stats["score"])
        if "/benches/" in p or re.search(r"(?:^|[_/])(bench|benchmark|cost|speed|perf)(?:[_. /]|$)", p):
            stats["hints"] += 1
        counts[mode] += 1

columns = ["Rust", "WGSL", "lexical", "routines", "leads", "score", "prompts", "hints"]
areas = sorted((k for k in totals if totals[k]), key=lambda k: (-totals[k]["score"], -totals[k]["leads"], k))
rows = [[k] + [totals[k][c] for c in columns] for k in areas]
with (DOC / "coverage.csv").open("w") as f:
    w = csv.writer(f, lineterminator="\n")
    w.writerow(["area"] + columns)
    w.writerows(rows)
header = ["Area", "Rust", "WGSL", "Lexical", "Rust routines", "Leads", "Peak score", "Text prompts", "Benchmark hints"]
table = "<tr>" + "".join(f"<th>{x}</th>" for x in header) + "</tr></thead><tbody>"
for row in rows:
    table += "<tr>" + "".join(f"<td>{html.escape(str(x))}</td>" for x in row) + "</tr>"
summary = (f'{counts["Rust"]:,} Rust files, {counts["WGSL"]} WGSL files and {counts["lexical"]} files checked by text patterns. '
           f'{sum(counts[m] for m in methods):,} Rust routine declarations, including {counts["trait method"]:,} trait methods. '
           f'{sum(len(h) for h in hits.values()):,} static leads across {len(areas)} areas.')
panel = f'''<!-- coverage start -->
<section class="panel full" id="coverage"><div class="eyebrow">Workspace coverage · tracked source</div><h2>Engine-wide performance review</h2>
<p>{summary}</p><details><summary>Explore all areas, including zero-finding files</summary>
<p>Includes tests, examples and tools. Peak score uses static rules without runtime weighting. Text prompts are separate lexical checks for platform and support code. Benchmark hints count filenames only. No row certifies runtime performance.</p>
<div class="scroll"><table><thead>{table}</tbody></table></div></details>
<p class="note">Run tools/perf-lint/coverage.py for the per-file and declaration inventories. Generated code, dynamic dispatch and actual execution frequency require separate checks.</p><a href="coverage.csv" download>Download area coverage (CSV)</a></section>
<!-- coverage end -->
'''
page = DOC / "summary.html"
s = re.sub(r"<!-- coverage start -->.*?<!-- coverage end -->\n", "", page.read_text(), flags=re.S)
marker = '<h1>Animated crowd performance</h1>'
s = s.replace(marker, '<h1>Engine performance</h1>')
marker = '<h1>Engine performance</h1>\n'
if s.count(marker) != 1:
    raise SystemExit("Missing dashboard heading")
page.write_text(s.replace(marker, marker + panel))
print(summary)
print(dict(counts))
